use std::{
    collections::{BTreeMap, BTreeSet},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::Duration,
};

use crate::{Action, ActionKind};

pub(super) type Task = Arc<dyn Fn(Vec<String>) -> Result<String, String> + Send + Sync>;

/// Periodic work that belongs to the application process, independently of any window.
/// Returning a message delivers a `WorkerEvent` to the scene on its UI thread.
pub struct Worker {
    id: u64,
    interval: Duration,
    on_start: bool,
    tick: Box<dyn FnMut() -> Option<String> + Send>,
}

impl Worker {
    pub fn new(
        id: u64,
        interval: Duration,
        tick: impl FnMut() -> Option<String> + Send + 'static,
    ) -> Self {
        Self {
            id,
            interval: interval.max(Duration::from_millis(20)),
            on_start: false,
            tick: Box::new(tick),
        }
    }

    pub fn start_immediately(mut self) -> Self {
        self.on_start = true;
        self
    }
}

struct Message {
    origin: u64,
    action: Action,
    task: bool,
}

pub(super) struct Jobs {
    tasks: BTreeMap<u64, Task>,
    running: BTreeSet<u64>,
    send: Sender<Message>,
    receive: Receiver<Message>,
    workers: Vec<Sender<()>>,
    #[cfg(debug_assertions)]
    threads: Option<crate::devtools::ThreadMonitor>,
}

impl Jobs {
    pub(super) fn new(
        tasks: BTreeMap<u64, Task>,
        workers: Vec<Worker>,
        #[cfg(debug_assertions)] threads: Option<crate::devtools::ThreadMonitor>,
    ) -> Result<Self, String> {
        let (send, receive) = mpsc::channel();
        let mut jobs = Self {
            tasks,
            send,
            receive,
            running: BTreeSet::new(),
            workers: Vec::new(),
            #[cfg(debug_assertions)]
            threads,
        };
        for mut worker in workers {
            let (stop, stopped) = mpsc::channel();
            let updates = jobs.send.clone();
            #[cfg(debug_assertions)]
            let monitor = jobs.threads.clone();
            thread::Builder::new()
                .name(format!("ffcrate-worker-{}", worker.id))
                .spawn(move || {
                    #[cfg(debug_assertions)]
                    let mut probe =
                        monitor.map(|monitor| monitor.probe(format!("Worker {}", worker.id)));
                    let mut due = worker.on_start;
                    loop {
                        if !due {
                            #[cfg(debug_assertions)]
                            let wait = match &mut probe {
                                Some(probe) => probe.receive(&stopped, Some(worker.interval)),
                                None => stopped.recv_timeout(worker.interval),
                            };
                            #[cfg(not(debug_assertions))]
                            let wait = stopped.recv_timeout(worker.interval);
                            if wait != Err(RecvTimeoutError::Timeout) {
                                break;
                            }
                        }
                        due = false;
                        #[cfg(debug_assertions)]
                        if let Some(probe) = &mut probe {
                            probe.tick();
                        }
                        let result = catch_unwind(AssertUnwindSafe(&mut worker.tick));
                        let (kind, value) = match result {
                            Ok(Some(value)) => (ActionKind::WorkerEvent, value),
                            Ok(None) => continue,
                            Err(_) => (ActionKind::TaskFailed, "background worker panicked".into()),
                        };
                        let mut action = Action::new(0, worker.id, kind);
                        action.value = value;
                        if updates
                            .send(Message {
                                origin: 0,
                                action,
                                task: false,
                            })
                            .is_err()
                            || kind == ActionKind::TaskFailed
                        {
                            break;
                        }
                    }
                })
                .map_err(|error| error.to_string())?;
            jobs.workers.push(stop);
        }
        Ok(jobs)
    }

    pub(super) fn start(&mut self, id: u64, origin: u64, input: Vec<String>) -> Result<(), String> {
        if self.running.contains(&id) {
            return Ok(());
        }
        let task = self
            .tasks
            .get(&id)
            .ok_or_else(|| format!("unregistered background task {id}"))?
            .clone();
        let updates = self.send.clone();
        #[cfg(debug_assertions)]
        let monitor = self.threads.clone();
        thread::Builder::new()
            .name(format!("ffcrate-task-{id}"))
            .spawn(move || {
                #[cfg(debug_assertions)]
                let probe = monitor.map(|monitor| {
                    let mut probe = monitor.probe(format!("Task {id}"));
                    probe.tick();
                    probe
                });
                let result = catch_unwind(AssertUnwindSafe(|| task(input)))
                    .unwrap_or_else(|_| Err("background task panicked".into()));
                #[cfg(debug_assertions)]
                drop(probe);
                let mut action = Action::new(
                    0,
                    id,
                    if result.is_ok() {
                        ActionKind::TaskSucceeded
                    } else {
                        ActionKind::TaskFailed
                    },
                );
                action.value = result.unwrap_or_else(|error| error);
                let _ = updates.send(Message {
                    origin,
                    action,
                    task: true,
                });
            })
            .map_err(|error| error.to_string())?;
        self.running.insert(id);
        Ok(())
    }

    pub(super) fn poll(&mut self) -> Vec<(u64, Action)> {
        self.receive
            .try_iter()
            .take(64)
            .map(|message| {
                if message.task {
                    self.running.remove(&message.action.id);
                }
                (message.origin, message.action)
            })
            .collect()
    }
}
