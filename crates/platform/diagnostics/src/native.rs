use super::{Breadcrumb, Build, Event, InterruptedSession};
use ffcrate_storage::{Durability, Edit, Options, Store, Value};
use ffcrate_system::wire;
use std::{
    io,
    path::Path,
    sync::mpsc::{self, SyncSender},
    thread::{self, JoinHandle},
    time::{SystemTime, UNIX_EPOCH},
};

const ACTIVE: &str = "active";
const SEQUENCE: &str = "sequence";
const MAX_EVENTS: usize = 64;
const MAX_REPORTS: usize = 8;

/// The store lock identifies the process owning this journal. Use a separate
/// path for app instances permitted to run concurrently.
pub struct Journal {
    store: Store,
    header: String,
    next: u64,
}

impl Journal {
    pub fn start(path: impl AsRef<Path>, build: Build) -> io::Result<Self> {
        let fields = [
            build.application,
            build.version,
            build.number,
            build.symbols,
        ];
        if fields.iter().any(|field| {
            field.is_empty() || field.len() > 256 || field.chars().any(char::is_control)
        }) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid diagnostic build identity",
            ));
        }
        let mut store = Store::open_with(
            path,
            Options {
                durability: Durability::Sync,
                max_file_bytes: 8 * 1024 * 1024,
                ..Options::default()
            },
        )?;
        let next = match store.get(SEQUENCE) {
            Some(Value::Integer(value)) => value.saturating_add(1),
            _ => 1,
        };
        let mut header_fields = vec![next.to_string(), now().to_string()];
        header_fields.extend(fields);
        let header = wire::packet("session", &header_fields);
        let mut edits = vec![
            Edit::Set(SEQUENCE, Value::Integer(next)),
            Edit::Set(ACTIVE, Value::Text(&header)),
        ];
        let recovered = match store.get(ACTIVE) {
            Some(Value::Text(previous)) => {
                let mut lines = vec![previous.to_owned()];
                let mut events = store
                    .keys()
                    .filter_map(|key| event_row(&store, key))
                    .collect::<Vec<_>>();
                events.sort_by_key(|row| row.0);
                lines.extend(events.into_iter().map(|(_, row)| row));
                let report = lines.join("\n");
                let slot = format!("report-{}", (next as usize) % MAX_REPORTS);
                Some((slot, report))
            }
            _ => None,
        };
        if let Some((key, payload)) = &recovered {
            edits.push(Edit::Set(key, Value::Text(payload)));
        }
        let old_events = store
            .keys()
            .filter(|key| key.starts_with("event-"))
            .map(str::to_owned)
            .collect::<Vec<_>>();
        edits.extend(old_events.iter().map(|key| Edit::Remove(key)));
        store.apply(edits)?;
        Ok(Self {
            store,
            header,
            next: 0,
        })
    }

    pub fn reports(&self) -> Vec<InterruptedSession> {
        let mut reports = self
            .store
            .keys()
            .filter_map(|key| {
                if !key.starts_with("report-") {
                    return None;
                }
                let Value::Text(raw) = self.store.get(key)? else {
                    return None;
                };
                parse_report(raw)
            })
            .collect::<Vec<_>>();
        reports.sort_by_key(|report| std::cmp::Reverse(report.id));
        reports
    }

    pub fn acknowledge(&mut self, id: u64) -> io::Result<bool> {
        let key = format!("report-{}", id.wrapping_add(1) % MAX_REPORTS as u64);
        let matches = match self.store.get(&key) {
            Some(Value::Text(raw)) => parse_report(raw).is_some_and(|report| report.id == id),
            _ => false,
        };
        if matches {
            self.store.remove(&key)
        } else {
            Ok(false)
        }
    }

    pub fn record(&mut self, event: Event) -> io::Result<()> {
        let (kind, id) = match event {
            Event::Action(id) => ("action", id),
            Event::OpenWindow(id) => ("open", id),
            Event::CloseWindow(id) => ("close", id),
            Event::TaskFailed(id) => ("failure", id),
            Event::Marker(id) => ("marker", id),
        };
        let index = self.next;
        let row = wire::packet(
            kind,
            &[index.to_string(), now().to_string(), id.to_string()],
        );
        self.store.set(
            &format!("event-{}", index % MAX_EVENTS as u64),
            Value::Text(&row),
        )?;
        self.next += 1;
        if self.next.is_multiple_of(2048) {
            self.store.compact()?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<()> {
        if self.store.get(ACTIVE) == Some(Value::Text(&self.header)) {
            self.store.remove(ACTIVE)?;
        }
        Ok(())
    }
}

fn event_row(store: &Store, key: &str) -> Option<(u64, String)> {
    if !key.starts_with("event-") {
        return None;
    }
    let Value::Text(row) = store.get(key)? else {
        return None;
    };
    let (_, fields) = wire::read(row)?;
    Some((fields.first()?.parse().ok()?, row.to_owned()))
}

fn parse_report(raw: &str) -> Option<InterruptedSession> {
    let mut lines = raw.lines();
    let (tag, fields) = wire::read(lines.next()?)?;
    let [id, started, application, version, number, symbols] = fields.as_slice() else {
        return None;
    };
    if tag != "session" {
        return None;
    }
    let breadcrumbs = lines
        .map(|line| {
            let (kind, fields) = wire::read(line)?;
            let [_, at, id] = fields.as_slice() else {
                return None;
            };
            let id = id.parse().ok()?;
            let event = match kind {
                "action" => Event::Action(id),
                "open" => Event::OpenWindow(id),
                "close" => Event::CloseWindow(id),
                "failure" => Event::TaskFailed(id),
                "marker" => Event::Marker(id),
                _ => return None,
            };
            Some(Breadcrumb {
                at_ms: at.parse().ok()?,
                event,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(InterruptedSession {
        id: id.parse().ok()?,
        started_at_ms: started.parse().ok()?,
        breadcrumbs,
        build: Build {
            application: application.clone(),
            version: version.clone(),
            number: number.clone(),
            symbols: symbols.clone(),
        },
    })
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}

enum Message {
    Record(Event),
    Finish,
}

/// Buffered recording for UI callers. Use `Journal::record` before a deliberate
/// crash or when the caller must wait for an event to reach disk.
pub struct Recorder {
    sender: SyncSender<Message>,
    thread: Option<JoinHandle<io::Result<()>>>,
}

impl Recorder {
    pub fn start(mut journal: Journal) -> io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel(MAX_EVENTS);
        let thread = thread::Builder::new()
            .name("ffcrate-release-diagnostics".into())
            .spawn(move || {
                for message in receiver {
                    match message {
                        Message::Record(event) => journal.record(event)?,
                        Message::Finish => return journal.finish(),
                    }
                }
                Ok(())
            })?;
        Ok(Self {
            sender,
            thread: Some(thread),
        })
    }

    pub fn record(&self, event: Event) -> bool {
        self.sender.try_send(Message::Record(event)).is_ok()
    }

    pub fn finish(mut self) -> io::Result<()> {
        let _ = self.sender.send(Message::Finish);
        self.thread
            .take()
            .unwrap()
            .join()
            .map_err(|_| io::Error::other("diagnostic writer stopped"))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovers_bounded_events_tied_to_previous_build() {
        let dir =
            std::env::temp_dir().join(format!("ffcrate-journal-{}-{}", std::process::id(), now()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("release.kv");
        let build = |symbols: &str| Build {
            application: "example".into(),
            version: "1.1".into(),
            number: "5".into(),
            symbols: symbols.into(),
        };
        let mut first = Journal::start(&path, build("previous-dsym")).unwrap();
        for id in 0..70 {
            first.record(Event::Marker(id)).unwrap();
        }
        drop(first);
        let mut second = Journal::start(&path, build("next-dsym")).unwrap();
        let [report] = second.reports().try_into().unwrap();
        assert_eq!(report.build.symbols, "previous-dsym");
        assert_eq!(report.breadcrumbs.len(), MAX_EVENTS);
        assert_eq!(report.breadcrumbs[0].event, Event::Marker(6));
        assert!(second.acknowledge(report.id).unwrap());
        let recorder = Recorder::start(second).unwrap();
        assert!(recorder.record(Event::Marker(99)));
        recorder.finish().unwrap();
        Journal::start(&path, build("next-dsym"))
            .map(|journal| assert!(journal.reports().is_empty()))
            .unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
