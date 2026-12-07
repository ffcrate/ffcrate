use super::{
    Download, File, Progress, Queue, Record, Reply, Sha256, State, Status, TemporaryFile, fs,
    invalid, io, wire,
};
use std::{
    io::{Read, Write},
    path::PathBuf,
};

/// A durable command addressed to the OS transfer owning this revision of a download.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackgroundCommand {
    Ensure,
    Pause,
    Cancel,
}

#[derive(Debug)]
pub struct BackgroundDownload<'a> {
    pub token: String,
    pub source: &'a str,
    pub limit: u64,
    /// Application-private destination for OS transports that accept a local path.
    pub staging: PathBuf,
}

#[derive(Debug)]
pub enum BackgroundStatus {
    Pending { received: u64, total: Option<u64> },
    Downloaded(PathBuf),
    Failed(String),
}

/// Host adapters reconcile by token after a crash between native submission and application startup.
pub trait BackgroundTransport {
    fn apply(
        &self,
        download: &BackgroundDownload<'_>,
        command: BackgroundCommand,
    ) -> io::Result<BackgroundStatus>;
}

impl Queue {
    /// Dispatch an OS transfer command. Other commands use the segmented queue.
    #[doc(hidden)]
    pub fn request_background(
        &self,
        namespace: &str,
        fields: &[String],
        transport: &impl BackgroundTransport,
    ) -> Option<Reply> {
        let response = match fields {
            [verb, fields @ ..] if verb == "enqueue_background" => Download::parse(fields)
                .filter(|spec| https(&spec.source))
                .ok_or_else(|| {
                    invalid("Background download requires an HTTPS URL without credentials")
                })
                .and_then(|spec| {
                    let id = spec.id;
                    self.enqueue_with(spec, Some(1))?;
                    self.background_progress(namespace, id, "inspect", transport)
                }),
            [verb, id]
                if matches!(
                    verb.as_str(),
                    "inspect" | "advance" | "pause" | "resume" | "cancel"
                ) =>
            {
                let id = id.parse().ok()?;
                let record = self.state.with(|store| Record::load(store, id)).ok()?;
                record.background?;
                self.background_progress(namespace, id, verb, transport)
            }
            _ => return None,
        };
        Some(response.map_or_else(
            |error| Reply::error(Status::Failed, error.to_string()),
            |progress| progress.reply(),
        ))
    }

    fn background_progress(
        &self,
        namespace: &str,
        id: u64,
        verb: &str,
        transport: &impl BackgroundTransport,
    ) -> io::Result<Progress> {
        let (item, status, progress) = self.state.with(|store| {
            let mut item = Record::load(store, id)?;
            let progress = self.recover(store, item.clone())?;
            if progress.state == State::Complete {
                let _ = transport.apply(
                    &self.background_job(namespace, &item),
                    BackgroundCommand::Cancel,
                );
                return Ok((item, None, progress));
            }

            let previous = item.state;
            item.state = match verb {
                "pause" if previous == State::Queued => State::Paused,
                "resume" => State::Queued,
                "cancel" => State::Cancelled,
                _ => previous,
            };
            if item.state != previous {
                if item.state == State::Queued
                    && matches!(previous, State::Failed | State::Cancelled)
                {
                    transport.apply(
                        &self.background_job(namespace, &item),
                        BackgroundCommand::Cancel,
                    )?;
                    item.background = Some(
                        item.background
                            .unwrap_or_default()
                            .checked_add(1)
                            .ok_or_else(|| invalid("Download generation overflow"))?,
                    );
                }
                item.version = item
                    .version
                    .checked_add(1)
                    .ok_or_else(|| invalid("Download revision overflow"))?;
                item.error.clear();
                item.save(store)?;
            }

            let command = match item.state {
                State::Queued => BackgroundCommand::Ensure,
                State::Paused => BackgroundCommand::Pause,
                State::Cancelled | State::Failed => BackgroundCommand::Cancel,
                State::Complete => unreachable!(),
            };
            let status = transport.apply(&self.background_job(namespace, &item), command)?;
            let progress = self.progress(&item);
            Ok((item, Some(status), progress))
        })?;
        match status {
            Some(BackgroundStatus::Pending { received, total })
                if matches!(item.state, State::Queued | State::Paused) =>
            {
                if received > item.spec.limit || total.is_some_and(|size| size > item.spec.limit) {
                    self.finish_background(
                        namespace,
                        item,
                        Err(invalid("Background download exceeds its limit")),
                        transport,
                    )
                } else {
                    Ok(Progress {
                        received,
                        total,
                        ..progress
                    })
                }
            }
            Some(BackgroundStatus::Downloaded(path)) if item.state == State::Queued => {
                let staged = self.verify_background(&path, &item);
                self.finish_background(namespace, item, staged, transport)
            }
            Some(BackgroundStatus::Failed(error)) if item.state == State::Queued => {
                self.finish_background(namespace, item, Err(invalid(error)), transport)
            }
            _ => Ok(progress),
        }
    }

    fn background_job<'a>(&self, namespace: &str, item: &'a Record) -> BackgroundDownload<'a> {
        let identity = wire::packet(
            namespace,
            &[
                item.spec.id.to_string(),
                item.background.unwrap_or_default().to_string(),
                item.spec.source.clone(),
                wire::hex(&item.spec.sha256),
            ],
        );
        let token = wire::hex(&ffcrate_crypto::sha256(identity.as_bytes()));
        let staging = self.root.join(format!("{token}.os-download"));
        BackgroundDownload {
            token,
            staging,
            source: &item.spec.source,
            limit: item.spec.limit,
        }
    }

    fn verify_background(
        &self,
        path: &std::path::Path,
        item: &Record,
    ) -> io::Result<(TemporaryFile, u64)> {
        let mut source = File::open(path)?;
        let metadata = source.metadata()?;
        if !metadata.is_file() || metadata.len() > item.spec.limit {
            return Err(invalid("Invalid staged background download"));
        }
        let (stage, mut file) = TemporaryFile::create_in(&self.root)?;
        let mut bytes = 0;
        let mut buffer = [0; 65536];
        let mut hash = Sha256::new();
        loop {
            let count = source.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            bytes += count as u64;
            if bytes > item.spec.limit {
                return Err(invalid("Background download exceeds its limit"));
            }
            hash.update(&buffer[..count]);
            file.write_all(&buffer[..count])?;
        }
        if bytes != metadata.len() || hash.finish() != item.spec.sha256 {
            return Err(invalid("Background download SHA-256 does not match"));
        }
        file.sync_all()?;
        Ok((stage, bytes))
    }

    fn finish_background(
        &self,
        namespace: &str,
        previous: Record,
        staged: io::Result<(TemporaryFile, u64)>,
        transport: &impl BackgroundTransport,
    ) -> io::Result<Progress> {
        self.state.with(|store| {
            let mut item = Record::load(store, previous.spec.id)?;
            if item.version != previous.version
                || item.state != previous.state
                || item.background != previous.background
            {
                return self.recover(store, item);
            }
            item.version = item
                .version
                .checked_add(1)
                .ok_or_else(|| invalid("Download revision overflow"))?;
            match staged {
                Ok((stage, size)) => {
                    let destination = self.finished(&item);
                    let directory = destination
                        .parent()
                        .ok_or_else(|| invalid("Missing destination folder"))?;
                    fs::create_dir_all(directory)?;
                    stage.persist(&destination)?;
                    #[cfg(unix)]
                    File::open(directory)?.sync_all()?;
                    item.received = size;
                    item.total = Some(size);
                    item.state = State::Complete;
                }
                Err(error) => {
                    item.error = error.to_string().chars().take(500).collect();
                    item.state = State::Failed;
                }
            }
            item.save(store)?;
            let _ = transport.apply(
                &self.background_job(namespace, &item),
                BackgroundCommand::Cancel,
            );
            Ok(self.progress(&item))
        })
    }
}

fn https(source: &str) -> bool {
    let authority = source
        .strip_prefix("https://")
        .and_then(|url| url.split(['/', '?']).next());
    authority.is_some_and(|host| !host.is_empty() && !host.contains(['@', '%']))
        && !source.contains(['#', '\\'])
        && !source
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
}
