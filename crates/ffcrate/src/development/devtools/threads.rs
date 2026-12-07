use std::{
    marker::PhantomData,
    rc::Rc,
    sync::{
        Arc, Mutex, MutexGuard,
        mpsc::{Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use super::{FrameCounter, Inspector, diagnostics::WorkerWatch};

const INTERVAL: Duration = Duration::from_nanos(16_666_667);
const RETAIN_FINISHED_MS: u64 = 9_000;

/// A debug monitor for application-owned threads. Each target thread runs its
/// own probe and publishes only the callbacks it could actually service.
#[derive(Clone)]
pub struct ThreadMonitor {
    epoch: Instant,
    threads: Arc<Mutex<Threads>>,
}

#[derive(Default)]
struct Threads {
    next: u64,
    lanes: Vec<Arc<Lane>>,
}

struct Lane {
    name: String,
    samples: Mutex<Samples>,
}

struct Samples {
    frames: FrameCounter,
    finished_at: Option<u64>,
    watchdog: WorkerWatch,
}

pub struct ThreadProbe {
    lane: Arc<Lane>,
    epoch: Instant,
    next: Instant,
    owner: PhantomData<Rc<()>>,
}

impl Default for ThreadMonitor {
    fn default() -> Self {
        Self {
            epoch: Instant::now(),
            threads: Arc::default(),
        }
    }
}

impl ThreadMonitor {
    /// Register from the thread being measured. Drop the probe when that thread ends.
    pub fn probe(&self, name: impl AsRef<str>) -> ThreadProbe {
        let now = Instant::now();
        let mut threads = lock(&self.threads);
        threads.next += 1;
        let lane = Arc::new(Lane {
            name: format!("{} · #{}", name.as_ref(), threads.next),
            samples: Mutex::new(Samples {
                frames: FrameCounter::new(milliseconds(self.epoch, now)),
                finished_at: None,
                watchdog: WorkerWatch::default(),
            }),
        });
        threads.lanes.push(lane.clone());
        ThreadProbe {
            lane,
            epoch: self.epoch,
            next: now,
            owner: PhantomData,
        }
    }

    pub(crate) fn publish(&self, inspector: &mut Inspector, rates: bool) {
        let now = milliseconds(self.epoch, Instant::now());
        lock(&self.threads).lanes.retain(|lane| {
            let mut samples = lock(&lane.samples);
            if samples
                .finished_at
                .is_some_and(|at| now.saturating_sub(at) >= RETAIN_FINISHED_MS)
            {
                inspector.remove_lane(&lane.name);
                return false;
            }
            let until = samples.finished_at.unwrap_or(now);
            let Samples {
                watchdog, frames, ..
            } = &mut *samples;
            watchdog.sample(inspector.diagnostics_mut(), &lane.name, until, frames);
            if rates {
                inspector.thread_rate(
                    &lane.name,
                    &samples.frames,
                    until,
                    samples.finished_at.is_some(),
                );
            }
            true
        });
    }
}

impl ThreadProbe {
    /// Service at most one scheduled callback at a turn of the event loop.
    pub fn tick(&mut self) {
        self.tick_at(Instant::now());
    }

    fn tick_at(&mut self, now: Instant) {
        let Some(late) = now.checked_duration_since(self.next) else {
            return;
        };
        lock(&self.lane.samples)
            .frames
            .tick(milliseconds(self.epoch, now));
        // Keep the original cadence. Skip expired deadlines after a long callback.
        let remainder = (late.as_nanos() % INTERVAL.as_nanos()) as u64;
        self.next = now + (INTERVAL - Duration::from_nanos(remainder));
    }

    /// Wait for work on the same thread that will run it. A timeout limits the
    /// whole wait, including any probes run while the receiver is idle.
    pub fn receive<T>(
        &mut self,
        receiver: &Receiver<T>,
        timeout: Option<Duration>,
    ) -> Result<T, RecvTimeoutError> {
        let deadline = timeout.and_then(|span| Instant::now().checked_add(span));
        loop {
            let now = Instant::now();
            self.tick_at(now);
            let probe_in = self.next.saturating_duration_since(now);
            let wait = deadline.map_or(probe_in, |at| {
                probe_in.min(at.saturating_duration_since(now))
            });
            match receiver.recv_timeout(wait) {
                Err(RecvTimeoutError::Timeout)
                    if !deadline.is_some_and(|at| Instant::now() >= at) => {}
                result => return result,
            }
        }
    }

    /// Wait in an idle loop with no input channel, servicing scheduled callbacks.
    pub fn sleep(&mut self, duration: Duration) {
        let deadline = Instant::now() + duration;
        loop {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            self.tick_at(now);
            thread::sleep(self.next.min(deadline).saturating_duration_since(now));
        }
    }
}

impl Drop for ThreadProbe {
    fn drop(&mut self) {
        lock(&self.lane.samples).finished_at = Some(milliseconds(self.epoch, Instant::now()));
    }
}

fn milliseconds(epoch: Instant, now: Instant) -> u64 {
    now.saturating_duration_since(epoch).as_millis() as u64
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_probe_returns_to_its_cadence_without_catching_up_after_a_block() {
        let monitor = ThreadMonitor::default();
        let mut probe = monitor.probe("Test");
        let start = probe.next;
        probe.tick_at(start);
        probe.tick_at(start + Duration::from_millis(2_230));
        assert!(probe.next > start + Duration::from_millis(2_230));
        for step in 1..=44 {
            probe.tick_at(start + Duration::from_millis(2_230) + INTERVAL * step);
        }
        let now = milliseconds(monitor.epoch, start + Duration::from_secs(3));
        assert_eq!(lock(&probe.lane.samples).frames.history(now), [1, 0, 45]);
    }
}
