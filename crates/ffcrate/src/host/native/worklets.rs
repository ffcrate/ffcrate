use crate::{Action, ActionKind, WorkletCommand};
use std::{
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

pub(super) type Program =
    Arc<dyn Fn(WorkletContext, String) -> Result<String, String> + Send + Sync>;

/// Host-owned value shared between Rust threads. Read a snapshot before drawing or scheduling work.
pub struct SharedValue<T>(Arc<Mutex<T>>);

impl<T> Clone for SharedValue<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> SharedValue<T> {
    pub fn new(value: T) -> Self {
        Self(Arc::new(Mutex::new(value)))
    }

    pub fn set(&self, value: T) {
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = value;
    }

    pub fn snapshot(&self) -> T
    where
        T: Clone,
    {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

pub struct WorkletContext {
    cancelled: Arc<AtomicBool>,
    progress: SharedValue<Option<String>>,
}

impl WorkletContext {
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// Queues the latest progress value for the UI thread. Several writes in a frame coalesce.
    pub fn report(&self, value: impl Into<String>) {
        if !self.cancelled() {
            self.progress.set(Some(value.into()));
        }
    }
}

type Key = (u64, u64);

struct Job {
    input: String,
    cancelled: Arc<AtomicBool>,
}

struct Lane {
    generation: u64,
    program: u64,
    send: Sender<Job>,
    cancelled: Option<Arc<AtomicBool>>,
    progress: SharedValue<Option<String>>,
}

struct Finished {
    key: Key,
    generation: u64,
    result: Result<String, String>,
}

pub(super) struct Worklets {
    programs: BTreeMap<u64, Program>,
    lanes: BTreeMap<Key, Lane>,
    finished: Receiver<Finished>,
    send: Sender<Finished>,
    generation: u64,
    #[cfg(debug_assertions)]
    threads: Option<crate::devtools::ThreadMonitor>,
}

impl Worklets {
    pub(super) fn new(programs: BTreeMap<u64, Program>) -> Self {
        let (send, finished) = mpsc::channel();
        Self {
            programs,
            lanes: BTreeMap::new(),
            finished,
            send,
            generation: 0,
            #[cfg(debug_assertions)]
            threads: None,
        }
    }

    #[cfg(debug_assertions)]
    pub(super) fn profile(mut self, threads: Option<crate::devtools::ThreadMonitor>) -> Self {
        self.threads = threads;
        self
    }

    pub(super) fn command(&mut self, window: u64, command: WorkletCommand) -> Option<Action> {
        let (id, result) = match command {
            WorkletCommand::Spawn {
                lane,
                program,
                name,
            } => (
                lane,
                self.spawn((window, lane), program, &name)
                    .map(|()| Some((ActionKind::WorkletStarted, name))),
            ),
            WorkletCommand::Run { lane, input } => {
                (lane, self.run((window, lane), input).map(|()| None))
            }
            WorkletCommand::Cancel(lane) => {
                if let Some(cancelled) = self
                    .lanes
                    .get(&(window, lane))
                    .and_then(|thread| thread.cancelled.as_ref())
                {
                    cancelled.store(true, Ordering::Release);
                }
                return None;
            }
            WorkletCommand::Stop(lane) => {
                self.remove((window, lane));
                (lane, Ok(Some((ActionKind::WorkletStopped, String::new()))))
            }
        };
        match result {
            Ok(Some((kind, value))) => Some(message(id, kind, value)),
            Ok(None) => None,
            Err(value) => Some(message(id, ActionKind::WorkletFailed, value)),
        }
    }

    fn spawn(&mut self, key: Key, program: u64, name: &str) -> Result<(), String> {
        if let Some(lane) = self.lanes.get(&key) {
            return if lane.program == program {
                Ok(())
            } else {
                Err("worklet lane already uses another handler".into())
            };
        }
        let callback = self
            .programs
            .get(&program)
            .ok_or_else(|| format!("unknown worklet handler {program}"))?
            .clone();
        let (send, receive) = mpsc::channel::<Job>();
        let progress = SharedValue::new(None);
        let worker_progress = progress.clone();
        let completed = self.send.clone();
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        let name: String = name.chars().filter(|c| !c.is_control()).take(48).collect();
        #[cfg(debug_assertions)]
        let monitor = self.threads.clone();
        thread::Builder::new()
            .name(format!("ffcrate-{name}"))
            .spawn(move || {
                #[cfg(debug_assertions)]
                let mut probe = monitor.map(|monitor| monitor.probe(format!("Worklet {name}")));
                loop {
                    #[cfg(debug_assertions)]
                    let received = match &mut probe {
                        Some(probe) => probe.receive(&receive, None).map_err(|_| mpsc::RecvError),
                        None => receive.recv(),
                    };
                    #[cfg(not(debug_assertions))]
                    let received = receive.recv();
                    let Ok(job) = received else {
                        break;
                    };
                    let result = if job.cancelled.load(Ordering::Acquire) {
                        Ok(String::new())
                    } else {
                        let context = WorkletContext {
                            cancelled: job.cancelled,
                            progress: worker_progress.clone(),
                        };
                        catch_unwind(AssertUnwindSafe(|| callback(context, job.input)))
                            .unwrap_or_else(|_| Err("worklet handler panicked".into()))
                    };
                    if completed
                        .send(Finished {
                            key,
                            generation,
                            result,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .map_err(|error| error.to_string())?;
        self.lanes.insert(
            key,
            Lane {
                generation,
                program,
                send,
                progress,
                cancelled: None,
            },
        );
        Ok(())
    }

    fn run(&mut self, key: Key, input: String) -> Result<(), String> {
        let lane = self
            .lanes
            .get_mut(&key)
            .ok_or("spawn the worklet before scheduling work")?;
        if lane.cancelled.is_some() {
            return Err("worklet already has a job".into());
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        lane.send
            .send(Job {
                input,
                cancelled: cancelled.clone(),
            })
            .map_err(|_| "worklet thread stopped")?;
        lane.cancelled = Some(cancelled);
        Ok(())
    }

    fn remove(&mut self, key: Key) {
        if let Some(lane) = self.lanes.remove(&key)
            && let Some(cancelled) = lane.cancelled
        {
            cancelled.store(true, Ordering::Release);
        }
    }

    pub(super) fn close_window(&mut self, window: u64) {
        let keys: Vec<_> = self
            .lanes
            .keys()
            .copied()
            .filter(|(origin, _)| *origin == window)
            .collect();
        for key in keys {
            self.remove(key);
        }
    }

    pub(super) fn poll(&mut self) -> Vec<(u64, Action)> {
        let mut updates = Vec::new();
        for ((window, id), lane) in &self.lanes {
            if let Some(value) = lane
                .progress
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
            {
                updates.push((*window, message(*id, ActionKind::WorkletProgress, value)));
            }
        }
        for done in self.finished.try_iter().take(64) {
            let Some(lane) = self
                .lanes
                .get_mut(&done.key)
                .filter(|lane| lane.generation == done.generation)
            else {
                continue;
            };
            let (window, id) = done.key;
            let cancelled = lane
                .cancelled
                .take()
                .is_some_and(|flag| flag.load(Ordering::Acquire));
            if let Some(value) = lane
                .progress
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
            {
                updates.push((window, message(id, ActionKind::WorkletProgress, value)));
            }
            let (kind, value) = match done.result {
                _ if cancelled => (ActionKind::WorkletCancelled, String::new()),
                Ok(value) => (ActionKind::WorkletSucceeded, value),
                Err(error) => (ActionKind::WorkletFailed, error),
            };
            updates.push((window, message(id, kind, value)));
        }
        updates
    }
}

impl Drop for Worklets {
    fn drop(&mut self) {
        for lane in self.lanes.values() {
            if let Some(cancelled) = &lane.cancelled {
                cancelled.store(true, Ordering::Release);
            }
        }
    }
}

fn message(id: u64, kind: ActionKind, value: String) -> Action {
    let mut action = Action::new(0, id, kind);
    action.value = value;
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn thread_runs_a_job_and_delivers_cooperative_cancellation() {
        let owner = thread::current().id();
        let program: Program = Arc::new(move |context, _| {
            assert_ne!(thread::current().id(), owner);
            context.report("started");
            let until = Instant::now() + Duration::from_secs(2);
            while !context.cancelled() && Instant::now() < until {
                thread::sleep(Duration::from_millis(1));
            }
            Ok("complete".into())
        });
        let mut pool = Worklets::new(BTreeMap::from([(1, program)]));
        assert_eq!(
            pool.command(
                7,
                WorkletCommand::Spawn {
                    lane: 42,
                    program: 1,
                    name: "test".into()
                }
            )
            .unwrap()
            .kind,
            ActionKind::WorkletStarted
        );
        assert!(
            pool.command(
                7,
                WorkletCommand::Run {
                    lane: 42,
                    input: String::new()
                }
            )
            .is_none()
        );
        let next = |pool: &mut Worklets, kind| {
            let until = Instant::now() + Duration::from_secs(2);
            loop {
                if let Some((window, action)) = pool
                    .poll()
                    .into_iter()
                    .find(|(_, action)| action.kind == kind)
                {
                    assert_eq!((window, action.id), (7, 42));
                    break;
                }
                assert!(Instant::now() < until, "worklet did not report {kind:?}");
                thread::sleep(Duration::from_millis(1));
            }
        };
        next(&mut pool, ActionKind::WorkletProgress);
        pool.command(7, WorkletCommand::Cancel(42));
        next(&mut pool, ActionKind::WorkletCancelled);
        pool.close_window(7);
        assert!(pool.lanes.is_empty());
    }
}
