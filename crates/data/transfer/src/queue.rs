use crate::{Download, Progress, State};
use ffcrate_crypto::Sha256;
use ffcrate_files::TemporaryFile;
use ffcrate_http::{Range, Response};
use ffcrate_network::Availability;
use ffcrate_storage::{Durability, Options, SharedStore, Store, Value};
use ffcrate_system::{Reply, Status, wire};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

pub(crate) mod background;

pub struct Queue {
    root: PathBuf,
    state: SharedStore,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Drain {
    Idle,
    AwaitingNetwork,
    Interrupted,
}

#[derive(Clone, Debug)]
struct Record {
    spec: Download,
    state: State,
    received: u64,
    total: Option<u64>,
    version: u64,
    etag: String,
    error: String,
    background: Option<u64>,
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

impl Record {
    fn save(&self, store: &mut Store) -> io::Result<()> {
        let mut fields = self.spec.fields();
        fields.extend([
            self.state.name().into(),
            self.received.to_string(),
            self.total.map(|size| size.to_string()).unwrap_or_default(),
            self.version.to_string(),
            self.etag.clone(),
            self.error.clone(),
        ]);
        let tag = if let Some(generation) = self.background {
            fields.push(generation.to_string());
            "transfer2"
        } else {
            "transfer1"
        };
        store.set(
            &self.spec.id.to_string(),
            Value::Text(&wire::packet(tag, &fields)),
        )
    }

    fn load(store: &Store, id: u64) -> io::Result<Self> {
        let record = (|| {
            let Value::Text(value) = store.get(&id.to_string())? else {
                return None;
            };
            let (tag, fields) = wire::read(value)?;
            let (spec, details) = fields.split_at_checked(6)?;
            let (details, generation) = match tag {
                "transfer1" => (details, None),
                "transfer2" => {
                    let (generation, details) = details.split_last()?;
                    (details, Some(generation.parse().ok()?))
                }
                _ => return None,
            };
            let [state, received, total, version, etag, error] = details else {
                return None;
            };
            Some(Self {
                spec: Download::parse(spec)?,
                state: State::parse(state)?,
                received: received.parse().ok()?,
                total: total.parse().ok(),
                version: version.parse().ok()?,
                etag: etag.clone(),
                error: error.clone(),
                background: generation,
            })
        })();
        record.ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "No download with this identity")
        })
    }
}

impl Queue {
    pub fn open(root: impl Into<PathBuf>) -> io::Result<Self> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        let state = SharedStore::new(
            root.join("queue.ffkv"),
            Options {
                durability: Durability::Sync,
                ..Options::default()
            },
        );
        Ok(Self { root, state })
    }

    pub fn enqueue(&self, spec: Download) -> io::Result<Progress> {
        self.enqueue_with(spec, None)
    }

    fn enqueue_with(&self, spec: Download, background: Option<u64>) -> io::Result<Progress> {
        if !spec.valid() {
            return Err(invalid("Invalid download parameters"));
        }
        self.state.with(|store| {
            if let Ok(existing) = Record::load(store, spec.id) {
                if existing.spec != spec || existing.background.is_some() != background.is_some() {
                    return Err(invalid(
                        "The download identity already describes another job",
                    ));
                }
                return self.recover(store, existing);
            }
            if store.keys().count() >= 512 {
                return Err(invalid("Download queue has reached its limit"));
            }
            let record = Record {
                spec,
                state: State::Queued,
                received: 0,
                total: None,
                version: 1,
                etag: String::new(),
                error: String::new(),
                background,
            };
            record.save(store)?;
            Ok(self.progress(&record))
        })
    }

    pub fn jobs(&self) -> io::Result<Vec<Progress>> {
        self.state.with(|store| {
            let ids: Vec<_> = store.keys().filter_map(|id| id.parse().ok()).collect();
            ids.into_iter()
                .map(|id| self.recover(store, Record::load(store, id)?))
                .collect()
        })
    }

    pub fn inspect(&self, id: u64) -> io::Result<Progress> {
        self.state
            .with(|store| self.recover(store, Record::load(store, id)?))
    }

    pub fn pause(&self, id: u64) -> io::Result<Progress> {
        self.change(id, State::Paused)
    }
    pub fn resume(&self, id: u64) -> io::Result<Progress> {
        self.change(id, State::Queued)
    }
    pub fn cancel(&self, id: u64) -> io::Result<Progress> {
        self.change(id, State::Cancelled)
    }

    fn change(&self, id: u64, state: State) -> io::Result<Progress> {
        self.state.with(|store| {
            let mut item = Record::load(store, id)?;
            if item.background.is_some() {
                return Err(invalid("Use the host background transport for this job"));
            }
            if item.state == State::Complete || item.state == state {
                return Ok(self.progress(&item));
            }
            if state == State::Cancelled || item.state == State::Cancelled {
                item.received = 0;
                item.total = None;
                item.etag.clear();
            }
            item.error.clear();
            item.version = item
                .version
                .checked_add(1)
                .ok_or_else(|| invalid("Job revision overflow"))?;
            item.state = state;
            item.save(store)?;
            if state == State::Cancelled {
                remove(&self.part(id))?;
            }
            Ok(self.progress(&item))
        })
    }

    pub fn advance(&self, id: u64) -> io::Result<Progress> {
        let item = self.state.with(|store| Record::load(store, id))?;
        if item.background.is_some() {
            return Err(invalid("The operating system owns this download"));
        }
        if item.state != State::Queued || self.finished(&item).is_file() {
            return self.inspect(id);
        }
        let (temp, file) = TemporaryFile::create_in(&self.root)?;
        drop(file);
        if let Err(error) =
            stage(&item, temp.path()).and_then(|response| self.commit(&item, &temp, response))
        {
            self.state.with(|store| {
                let mut current = Record::load(store, id)?;
                if current.version == item.version && current.state == State::Queued {
                    current.state = State::Failed;
                    current.error = error.to_string().chars().take(500).collect();
                    current.save(store)?;
                }
                Ok(())
            })?;
        }
        self.inspect(id)
    }

    /// Run one queued segment so a scheduler can interleave transfers.
    pub fn advance_next(&self) -> io::Result<Option<Progress>> {
        let next = self.segment_jobs()?.into_iter().next();
        next.map(|job| self.advance(job)).transpose()
    }

    fn segment_jobs(&self) -> io::Result<Vec<u64>> {
        self.state.with(|store| {
            let mut ids = Vec::new();
            for id in store.keys().filter_map(|id| id.parse().ok()) {
                let job = Record::load(store, id)?;
                if job.state == State::Queued && job.background.is_none() {
                    ids.push(id);
                }
            }
            Ok(ids)
        })
    }

    /// Run pending jobs on a worker, checking connectivity between durable segments.
    /// Feed `Snapshot::connected` into `connection`. An unknown path can still
    /// reach a destination, including servers available only on a local network.
    pub fn drain(
        &self,
        mut connection: impl FnMut() -> Availability,
        mut interrupted: impl FnMut() -> bool,
        mut progress: impl FnMut(Progress),
    ) -> io::Result<Drain> {
        loop {
            if interrupted() {
                return Ok(Drain::Interrupted);
            }
            let mut ids = self.segment_jobs()?;
            if ids.is_empty() {
                return Ok(Drain::Idle);
            }
            ids.sort_unstable();
            let mut waiting = false;
            let mut advanced = false;
            for id in ids {
                if interrupted() {
                    return Ok(Drain::Interrupted);
                }
                let job = self.state.with(|store| Record::load(store, id))?;
                if job.spec.source.starts_with("https://") && connection() == Availability::No {
                    waiting = true;
                    continue;
                }
                progress(self.advance(id)?);
                advanced = true;
            }
            if !advanced && waiting {
                return Ok(Drain::AwaitingNetwork);
            }
        }
    }

    fn commit(
        &self,
        previous: &Record,
        stage: &TemporaryFile,
        response: Response,
    ) -> io::Result<()> {
        let count = fs::metadata(stage.path())?.len();
        let (offset, total) = validate(previous, &response, count)?;
        self.state.with(|store| {
            let mut item = Record::load(store, previous.spec.id)?;
            if item.version != previous.version || item.state != State::Queued {
                return Ok(());
            }
            let part = self.part(item.spec.id);
            let mut output = OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&part)?;
            if output.metadata()?.len() < offset {
                return Err(invalid("Missing verified download checkpoint"));
            }
            output.set_len(offset)?;
            output.seek(SeekFrom::Start(offset))?;
            io::copy(&mut File::open(stage.path())?, &mut output)?;
            output.sync_all()?;
            drop(output);
            item.received = offset + count;
            item.total = Some(total);
            item.etag = strong(&response.etag).unwrap_or_default().into();
            item.version += 1;
            if item.received == total {
                if digest(&part)? != item.spec.sha256 {
                    item.error = "Download SHA-256 does not match".into();
                    item.state = State::Failed;
                    item.received = 0;
                    item.etag.clear();
                    item.save(store)?;
                    remove(&part)?;
                    return Ok(());
                }
                let ready = self.finished(&item);
                fs::create_dir_all(ready.parent().expect("queue file parent"))?;
                fs::rename(&part, ready)?;
                #[cfg(unix)]
                File::open(self.root.join(format!("{}.ready", item.spec.id)))?.sync_all()?;
                item.state = State::Complete;
            }
            item.save(store)
        })
    }

    fn recover(&self, store: &mut Store, mut item: Record) -> io::Result<Progress> {
        let ready = self.finished(&item);
        if item.state != State::Complete && item.state != State::Cancelled && ready.is_file() {
            if digest(&ready)? != item.spec.sha256 {
                return Err(invalid("Published download failed recovery verification"));
            }
            item.received = ready.metadata()?.len();
            item.total = Some(item.received);
            item.state = State::Complete;
            item.error.clear();
            item.save(store)?;
        }
        if item.state == State::Complete && !ready.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "The published download is missing",
            ));
        }
        Ok(self.progress(&item))
    }

    fn finished(&self, item: &Record) -> PathBuf {
        self.root
            .join(format!("{}.ready", item.spec.id))
            .join(&item.spec.name)
    }

    fn part(&self, id: u64) -> PathBuf {
        self.root.join(format!("{id}.part"))
    }

    fn progress(&self, item: &Record) -> Progress {
        Progress {
            id: item.spec.id,
            state: item.state,
            received: item.received,
            total: item.total,
            locator: (item.state == State::Complete)
                .then(|| self.finished(item).to_string_lossy().into_owned()),
            error: (!item.error.is_empty()).then(|| item.error.clone()),
        }
    }

    #[doc(hidden)]
    pub fn request(&self, fields: &[String]) -> Reply {
        let result = match fields {
            [verb, fields @ ..] if verb == "enqueue" => Download::parse(fields)
                .ok_or_else(|| invalid("Invalid download request"))
                .and_then(|spec| self.enqueue(spec)),
            [verb, id] => id
                .parse()
                .map_err(|_| invalid("Invalid download identity"))
                .and_then(|id| match verb.as_str() {
                    "inspect" => self.inspect(id),
                    "advance" => self.advance(id),
                    "pause" => self.pause(id),
                    "resume" => self.resume(id),
                    "cancel" => self.cancel(id),
                    _ => Err(invalid("Unknown download control")),
                }),
            _ => Err(invalid("Invalid download request")),
        };
        result.map_or_else(
            |error| Reply::error(Status::Failed, error.to_string()),
            |progress| progress.reply(),
        )
    }
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn strong(tag: &str) -> Option<&str> {
    (tag.len() >= 2
        && tag.len() <= 512
        && tag.starts_with('"')
        && tag.ends_with('"')
        && !tag.chars().any(char::is_control))
    .then_some(tag)
}

fn stage(item: &Record, path: &Path) -> io::Result<Response> {
    let end = (item.received + u64::from(item.spec.chunk) - 1).min(item.spec.limit - 1);
    if item.spec.source.starts_with("https://") {
        return ffcrate_http::fetch_range(
            &item.spec.source,
            path,
            Range {
                start: item.received,
                end,
                limit: item.spec.limit,
                validator: strong(&item.etag),
            },
        )
        .map_err(io::Error::other);
    }
    let local = Path::new(&item.spec.source);
    if !local.is_absolute() {
        return Err(invalid("Expected an HTTPS URL or an absolute local source"));
    }
    let mut source = File::open(local)?;
    let total = source.metadata()?.len();
    if total == 0 || total > item.spec.limit || item.received >= total {
        return Err(invalid("Local source size is outside the download bounds"));
    }
    let end = end.min(total - 1);
    source.seek(SeekFrom::Start(item.received))?;
    let mut output = OpenOptions::new().write(true).truncate(true).open(path)?;
    io::copy(&mut source.take(end - item.received + 1), &mut output)?;
    Ok(Response {
        status: 206,
        content_range: format!("bytes {}-{end}/{total}", item.received),
        etag: format!("\"{}\"", wire::hex(&item.spec.sha256)),
    })
}

fn validate(item: &Record, response: &Response, size: u64) -> io::Result<(u64, u64)> {
    if size > item.spec.limit {
        return Err(invalid("Download exceeds its limit"));
    }
    if response.status == 200 {
        return Ok((0, size));
    }
    let values = (|| {
        let (bounds, total) = response
            .content_range
            .strip_prefix("bytes ")?
            .split_once('/')?;
        let (start, end) = bounds.split_once('-')?;
        Some((
            start.parse::<u64>().ok()?,
            end.parse::<u64>().ok()?,
            total.parse::<u64>().ok()?,
        ))
    })();
    let Some((offset, end, total)) = values else {
        return Err(invalid("Missing or invalid Content-Range"));
    };
    if response.status != 206
        || offset != item.received
        || end < offset
        || end >= total
        || total > item.spec.limit
        || size == 0
        || end - offset + 1 != size
        || size > u64::from(item.spec.chunk)
        || item.total.is_some_and(|previous| previous != total)
        || strong(&item.etag).is_some_and(|tag| Some(tag) != strong(&response.etag))
    {
        return Err(invalid(
            "Server returned a range outside the saved checkpoint",
        ));
    }
    Ok((offset, total))
}

fn digest(path: &Path) -> io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let size = file.read(&mut buffer)?;
        if size == 0 {
            return Ok(hash.finish());
        }
        hash.update(&buffer[..size]);
    }
}
