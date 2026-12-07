//! OS-scheduled jobs with an application-owned handler and cooperative cancellation.
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use super::{Text, read_text};

type Job = fn(BackgroundContext) -> Result<(), String>;
static JOBS: Mutex<BTreeMap<&'static str, Job>> = Mutex::new(BTreeMap::new());
static RUNNING: Mutex<BTreeMap<u64, Arc<AtomicBool>>> = Mutex::new(BTreeMap::new());

pub struct BackgroundContext(Arc<AtomicBool>);

impl BackgroundContext {
    pub fn cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Network {
    #[default]
    Any,
    Connected,
    Unmetered,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Schedule {
    pub delay: Duration,
    pub interval: Option<Duration>,
    pub network: Network,
    pub charging: bool,
    pub idle: bool,
}

impl Schedule {
    fn validate(self) -> Result<(), String> {
        if self
            .interval
            .is_some_and(|interval| interval < Duration::from_secs(15 * 60))
        {
            return Err("a repeating background job requires at least 15 minutes".into());
        }
        if self.interval.is_some() && !self.delay.is_zero() {
            return Err("setting both a repeat interval and a delay is unsupported".into());
        }
        Ok(())
    }
}

/// Register at process entry, before UIKit launches or Android answers JobService.
pub fn register(id: &'static str, job: Job) -> Result<(), String> {
    if !id.contains('.')
        || id.len() > 160
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".-_".contains(&byte))
    {
        return Err("invalid background task identifier".into());
    }
    let mut jobs = JOBS.lock().map_err(|error| error.to_string())?;
    if jobs.contains_key(id) {
        return Err(format!("background task {id} is already registered"));
    }
    jobs.insert(id, job);
    Ok(())
}

/// Submit one run to the system. The delay is a lower bound.
pub fn schedule(id: &str, delay: Duration) -> Result<(), String> {
    schedule_with(
        id,
        Schedule {
            delay,
            ..Schedule::default()
        },
    )
}

/// Submit a background job with scheduling conditions. The OS chooses its actual execution time.
pub fn schedule_with(id: &str, schedule: Schedule) -> Result<(), String> {
    if !JOBS
        .lock()
        .map_err(|error| error.to_string())?
        .contains_key(id)
    {
        return Err("register the background task at process entry first".into());
    }
    schedule.validate()?;
    submit(id, Some(schedule))
}

/// Cancel the pending submission.
pub fn cancel(id: &str) -> Result<(), String> {
    submit(id, None)
}

/// Drain the same queue the scene opens through `ffcrate_transfer::Client`.
/// Register this in the application's OS job handler with `Network::Connected`
/// if its queue consists of online downloads.
#[cfg(all(feature = "transfer", feature = "mobile"))]
pub fn drain_transfers(
    context: &BackgroundContext,
    namespace: &str,
    progress: impl FnMut(ffcrate_transfer::Progress),
) -> Result<ffcrate_transfer::Drain, String> {
    if ffcrate_transfer::Client::new(namespace).is_none() {
        return Err("invalid transfer namespace".into());
    }
    let paths = super::paths().map_err(|error| error.to_string())?;
    let queue = ffcrate_transfer::Queue::open(paths.data.path().join("transfers").join(namespace))
        .map_err(|error| error.to_string())?;
    queue
        .drain(
            || ffcrate_transfer::Connectivity::Unknown,
            || context.cancelled(),
            progress,
        )
        .map_err(|error| error.to_string())
}

#[cfg(target_os = "ios")]
fn submit(id: &str, schedule: Option<Schedule>) -> Result<(), String> {
    unsafe extern "C" {
        fn ff_mobile_background_request(
            id: Text,
            delay: f64,
            interval: f64,
            conditions: u32,
        ) -> bool;
    }
    let (delay, interval, conditions) = if let Some(schedule) = schedule {
        if schedule.idle || schedule.network == Network::Unmetered {
            return Err("iOS background tasks cannot request idle or unmetered conditions".into());
        }
        (
            schedule.delay.as_secs_f64(),
            schedule.interval.map_or(0.0, |time| time.as_secs_f64()),
            u32::from(schedule.network == Network::Connected) | (u32::from(schedule.charging) << 1),
        )
    } else {
        (-1.0, 0.0, 0)
    };
    super::with_text(id, |id| unsafe {
        ff_mobile_background_request(id, delay, interval, conditions)
    })
    .then_some(())
    .ok_or("iOS could not submit this background refresh".into())
}

#[cfg(target_os = "android")]
fn submit(id: &str, schedule: Option<Schedule>) -> Result<(), String> {
    use ffcrate_android_bridge as bridge;
    let mut request = bridge::request(if schedule.is_some() { 0 } else { 1 });
    bridge::string(&mut request, id);
    if let Some(schedule) = schedule {
        for duration in [schedule.delay, schedule.interval.unwrap_or_default()] {
            request.extend_from_slice(
                &(duration.as_millis().min(i64::MAX as u128) as i64).to_be_bytes(),
            );
        }
        request.push(match schedule.network {
            Network::Any => 0,
            Network::Connected => 1,
            Network::Unmetered => 2,
        });
        request.push(u8::from(schedule.charging) | (u8::from(schedule.idle) << 1));
    }
    bridge::call(7, &request).map(|_| ())
}

#[unsafe(no_mangle)]
extern "C" fn ffcrate_background_start(
    name: Text,
    ticket: u64,
    complete: extern "C" fn(u64, bool),
) -> bool {
    let id = read_text(name.data, name.len);
    let Some(handler) = JOBS
        .lock()
        .ok()
        .and_then(|jobs| jobs.get(id.as_str()).copied())
    else {
        return false;
    };
    let control = Arc::new(AtomicBool::new(false));
    let Ok(mut running) = RUNNING.lock() else {
        return false;
    };
    if running.contains_key(&ticket) {
        return false;
    }
    running.insert(ticket, control.clone());
    if std::thread::Builder::new()
        .name(format!("background:{id}"))
        .spawn(move || {
            let result = std::panic::catch_unwind(|| handler(BackgroundContext(control.clone())));
            let success = matches!(result, Ok(Ok(()))) && !control.load(Ordering::Acquire);
            if let Ok(mut running) = RUNNING.lock() {
                running.remove(&ticket);
            }
            complete(ticket, success);
        })
        .is_err()
    {
        running.remove(&ticket);
        return false;
    }
    true
}

#[unsafe(no_mangle)]
extern "C" fn ffcrate_background_cancel(ticket: u64) {
    if let Ok(running) = RUNNING.lock()
        && let Some(control) = running.get(&ticket)
    {
        control.store(true, Ordering::Release);
    }
}
