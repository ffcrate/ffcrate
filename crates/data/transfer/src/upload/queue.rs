use super::{BackgroundProtocol, Control, State, Upload, UploadProgress};
use ffcrate_files::TemporaryFile;
use ffcrate_http::UploadCheckpoint;
use ffcrate_storage::{Durability, Options, SharedStore, Store, Value};
use ffcrate_system::{Reply, Status, wire};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

pub struct UploadQueue {
    root: PathBuf,
    journal: SharedStore,
}

struct Job {
    spec: Upload,
    status: UploadProgress,
    background: Option<BackgroundProtocol>,
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

impl Job {
    fn save(&self, store: &mut Store) -> io::Result<()> {
        let mut fields = self.spec.fields();
        fields.extend([
            self.status.sent.to_string(),
            self.status.total.to_string(),
            self.status.state.name().into(),
            match self.background {
                None => "0",
                Some(BackgroundProtocol::Tus) => "1",
                Some(BackgroundProtocol::Bits) => "bits",
            }
            .into(),
        ]);
        store.set(
            &self.spec.id.to_string(),
            Value::Text(&wire::packet("tus1", &fields)),
        )
    }
    fn load(store: &Store, id: u64) -> io::Result<Self> {
        let job = (|| {
            let Value::Text(raw) = store.get(&id.to_string())? else {
                return None;
            };
            let ("tus1", fields) = wire::read(raw)? else {
                return None;
            };
            let (spec, details) = fields.split_at_checked(5)?;
            let [sent, total, state, background @ ..] = details else {
                return None;
            };
            Some(Self {
                spec: Self::parse(spec)?,
                background: match background.first().map(String::as_str) {
                    None | Some("0") => None,
                    Some("1") => Some(BackgroundProtocol::Tus),
                    Some("bits") => Some(BackgroundProtocol::Bits),
                    _ => return None,
                },
                status: UploadProgress {
                    id,
                    sent: sent.parse().ok()?,
                    total: total.parse().ok()?,
                    state: State::parse(state)?,
                },
            })
        })();
        job.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Upload identity is unknown"))
    }
    fn parse(fields: &[String]) -> Option<Upload> {
        let [id, url, source, limit, chunk] = fields else {
            return None;
        };
        let spec = Upload {
            id: id.parse().ok()?,
            resource: url.clone(),
            source: source.clone(),
            limit: limit.parse().ok()?,
            chunk: chunk.parse().ok()?,
        };
        spec.valid().then_some(spec)
    }
}

impl UploadQueue {
    pub fn open(root: impl Into<PathBuf>) -> io::Result<Self> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        Ok(Self {
            journal: SharedStore::new(
                root.join("uploads.ffkv"),
                Options {
                    durability: Durability::Sync,
                    ..Options::default()
                },
            ),
            root,
        })
    }

    /// Stage an immutable copy before publishing the durable checkpoint. Run file and network work on a worker.
    pub fn enqueue(&self, spec: Upload) -> io::Result<UploadProgress> {
        self.enqueue_with(spec, None)
    }

    fn enqueue_with(
        &self,
        spec: Upload,
        background: Option<BackgroundProtocol>,
    ) -> io::Result<UploadProgress> {
        if !spec.valid()
            || !Path::new(&spec.source).is_absolute()
            || spec.limit > 16 * 1024 * 1024 * 1024
        {
            return Err(invalid("Invalid native upload parameters"));
        }
        self.journal.with(|store| {
            if let Ok(existing) = Job::load(store, spec.id) {
                if existing.spec != spec || existing.background != background {
                    return Err(invalid("Upload identity already describes another file"));
                }
                return Ok(existing.status);
            }
            if store.keys().count() >= 512 {
                return Err(invalid("Upload queue has reached its limit"));
            }
            let file = File::open(&spec.source)?;
            if !file.metadata()?.is_file() {
                return Err(invalid("The upload source must be a regular file"));
            }
            let (stage, mut output) = TemporaryFile::create_in(&self.root)?;
            let total = io::copy(&mut file.take(spec.limit + 1), &mut output)?;
            if total > spec.limit {
                return Err(invalid("Upload source exceeds its limit"));
            }
            output.sync_all()?;
            drop(output);
            stage.persist(&self.path(spec.id))?;
            let status = UploadProgress {
                id: spec.id,
                state: State::Queued,
                sent: 0,
                total,
            };
            let job = Job {
                spec,
                status,
                background,
            };
            job.save(store)?;
            Ok(job.status)
        })
    }

    fn path(&self, id: u64) -> PathBuf {
        self.root.join(format!("{id}.upload"))
    }

    pub fn control(&self, id: u64, control: Control) -> io::Result<UploadProgress> {
        if control == Control::Advance {
            return self.advance_with(id, |url, segment| {
                ffcrate_http::tus(url, segment).map_err(io::Error::other)
            });
        }
        self.journal.with(|store| {
            let mut job = Job::load(store, id)?;
            if job.background.is_some() {
                return Err(invalid("Upload is owned by the system queue"));
            }
            if !matches!(job.status.state, State::Complete | State::Cancelled)
                && control != Control::Inspect
            {
                job.status.state = match control {
                    Control::Pause => State::Paused,
                    Control::Resume => State::Queued,
                    Control::Cancel => State::Cancelled,
                    _ => unreachable!(),
                };
                job.save(store)?;
                if control == Control::Cancel {
                    remove(&self.path(id))?;
                }
            }
            Ok(job.status)
        })
    }

    /// Reconcile the server offset before every write, including recovery after an ambiguous response.
    pub fn advance_with(
        &self,
        id: u64,
        mut transport: impl FnMut(&str, Option<(u64, &[u8])>) -> io::Result<UploadCheckpoint>,
    ) -> io::Result<UploadProgress> {
        self.journal.with(|store| {
            let mut job = Job::load(store, id)?;
            if job.background.is_some() {
                return Err(invalid("Upload is owned by the system queue"));
            }
            if job.status.state != State::Queued {
                return Ok(job.status);
            }
            let url = &job.spec.resource;
            let head = transport(url, None)?;
            let len = job.status.total;
            if !matches!(head.status, 200 | 204) || head.length != Some(len) {
                return Err(invalid("Server upload size or status mismatch"));
            }
            let offset = head
                .offset
                .filter(|offset| *offset <= len && *offset >= job.status.sent)
                .ok_or_else(|| invalid("Server upload offset is invalid or moved backward"))?;
            let mut next = offset;
            if offset < len {
                let mut file = File::open(self.path(id))?;
                if file.metadata()?.len() != len {
                    return Err(invalid("Staged upload file size changed"));
                }
                file.seek(SeekFrom::Start(offset))?;
                let mut bytes = vec![0; (len - offset).min(u64::from(job.spec.chunk)) as usize];
                file.read_exact(&mut bytes)?;
                let patched = transport(url, Some((offset, &bytes)))?;
                next = offset + bytes.len() as u64;
                if patched.status != 204 || patched.offset != Some(next) {
                    return Err(invalid("Server did not confirm the upload segment"));
                }
            }
            job.status.sent = next;
            if next == len {
                job.status.state = State::Complete;
            }
            job.save(store)?;
            if next == len {
                remove(&self.path(id))?;
            }
            Ok(job.status)
        })
    }

    #[doc(hidden)]
    pub fn request(&self, fields: &[String]) -> Reply {
        let result = match fields {
            [verb, rest @ ..] if verb == "enqueue" => Job::parse(rest)
                .ok_or_else(|| invalid("Invalid upload"))
                .and_then(|job| self.enqueue(job)),
            [verb, id] => {
                let control = match verb.as_str() {
                    "advance" => Some(Control::Advance),
                    "inspect" => Some(Control::Inspect),
                    "pause" => Some(Control::Pause),
                    "resume" => Some(Control::Resume),
                    "cancel" => Some(Control::Cancel),
                    _ => None,
                };
                id.parse()
                    .ok()
                    .zip(control)
                    .ok_or_else(|| invalid("Invalid upload control"))
                    .and_then(|(id, action)| self.control(id, action))
            }
            _ => Err(invalid("Unknown upload request")),
        };
        result.map_or_else(
            |error| Reply::error(Status::Failed, error.to_string()),
            UploadProgress::reply,
        )
    }
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

impl UploadQueue {
    #[doc(hidden)]
    pub fn request_background(
        &self,
        fields: &[String],
        transport: &impl super::BackgroundTransport,
    ) -> Option<Reply> {
        let result = match fields {
            [verb, spec @ ..] if matches!(verb.as_str(), "enqueue_background" | "enqueue_bits") => {
                (|| {
                    let protocol = if verb == "enqueue_bits" {
                        BackgroundProtocol::Bits
                    } else {
                        BackgroundProtocol::Tus
                    };
                    if !transport.supports(protocol) {
                        return Err(io::Error::new(
                            io::ErrorKind::Unsupported,
                            "Background upload protocol unavailable",
                        ));
                    }
                    let spec =
                        Job::parse(spec).ok_or_else(|| invalid("Invalid background upload"))?;
                    let id = spec.id;
                    self.enqueue_with(spec, Some(protocol))?;
                    self.background_control(id, Control::Advance, transport)
                })()
            }
            [verb, id] => {
                let id = id.parse().ok()?;
                self.journal
                    .with(|store| Job::load(store, id))
                    .ok()?
                    .background?;
                let control = match verb.as_str() {
                    "inspect" => Control::Inspect,
                    "advance" => Control::Advance,
                    "pause" => Control::Pause,
                    "resume" => Control::Resume,
                    "cancel" => Control::Cancel,
                    _ => return None,
                };
                self.background_control(id, control, transport)
            }
            _ => return None,
        };
        Some(result.map_or_else(
            |error| {
                if error.kind() == io::ErrorKind::Unsupported {
                    Reply::unavailable(ffcrate_system::Operation::Upload)
                } else {
                    Reply::error(Status::Failed, error.to_string())
                }
            },
            UploadProgress::reply,
        ))
    }

    fn background_control(
        &self,
        id: u64,
        control: Control,
        transport: &impl super::BackgroundTransport,
    ) -> io::Result<UploadProgress> {
        use super::{BackgroundCommand as Command, BackgroundStatus as Progress, BackgroundUpload};
        use ffcrate_crypto::sha256;
        self.journal.with(|store| {
            let mut job = Job::load(store, id)?;
            let protocol = job
                .background
                .ok_or_else(|| invalid("Upload has no system transport"))?;
            if !transport.supports(protocol) {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "Background upload protocol unavailable",
                ));
            }
            let stage = self.path(id);
            let request = BackgroundUpload {
                token: wire::hex(&sha256(
                    format!("ffcrate.upload:{}:{}", self.root.display(), id).as_bytes(),
                )),
                url: &job.spec.resource,
                stage: stage.clone(),
                total: job.status.total,
                confirmed: job.status.sent,
                chunk: job.spec.chunk,
                protocol,
            };
            if job.status.state == State::Complete {
                transport.acknowledge(&request)?;
                remove(&stage)?;
                return Ok(job.status);
            }
            if job.status.state == State::Cancelled {
                return Ok(job.status);
            }
            let command = match control {
                Control::Inspect => Command::Inspect,
                Control::Cancel => Command::Cancel,
                Control::Pause => Command::Pause,
                Control::Advance if job.status.state != State::Queued => Command::Inspect,
                Control::Advance | Control::Resume => Command::Ensure,
            };
            let progress = transport.apply(&request, command)?;
            if control == Control::Cancel {
                job.status.state = State::Cancelled;
            } else {
                match progress {
                    Progress::Missing => {
                        if control == Control::Pause {
                            job.status.state = State::Paused;
                        }
                    }
                    Progress::Pending(sent) => {
                        if !(job.status.sent..=job.status.total).contains(&sent) {
                            return Err(invalid("Invalid system upload offset"));
                        }
                        job.status.sent = sent;
                        if control == Control::Pause {
                            job.status.state = State::Paused;
                        } else if command == Command::Ensure {
                            job.status.state = State::Queued;
                        }
                    }
                    Progress::Complete => {
                        job.status.sent = job.status.total;
                        job.status.state = State::Complete;
                    }
                    Progress::Failed(sent, message) => {
                        if (job.status.sent..=job.status.total).contains(&sent) {
                            job.status.sent = sent;
                        }
                        job.status.state = State::Failed;
                        job.save(store)?;
                        return Err(invalid(message));
                    }
                }
            }
            job.save(store)?;
            if job.status.state == State::Complete {
                transport.acknowledge(&request)?;
            }
            if matches!(job.status.state, State::Complete | State::Cancelled) {
                remove(&stage)?;
            }
            Ok(job.status)
        })
    }
}
