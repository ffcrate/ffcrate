//! Shared HTTPS image resolver for native FFCrate renderers.
use ffcrate_cache::{Admission, Cache, Config, GroupConfig, Limits, MemoryCache};
use ffcrate_files::TemporaryFile;
use std::{
    borrow::Cow,
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, SyncSender},
    },
    time::{Duration, Instant},
};

const MIB: u64 = 1024 * 1024;
const GROUP: &str = "images";
const DECODED: Limits = Limits {
    max_item_bytes: Some(24 * MIB),
    max_total_bytes: Some(64 * MIB),
};
static ACTIVE: RwLock<Option<Arc<Images>>> = RwLock::new(None);
static UPDATE: AtomicU64 = AtomicU64::new(0);
static DECODED_EPOCH: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct Settings {
    pub disk: Config,
    pub temporary: PathBuf,
    pub decoded: Limits,
    pub max_download_bytes: u64,
}

impl Settings {
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        let directory = directory.into();
        Self {
            temporary: directory.join("transient"),
            disk: Config::new(directory).group(GroupConfig::new(
                GROUP,
                Limits {
                    max_item_bytes: Some(16 * MIB),
                    max_total_bytes: Some(256 * MIB),
                },
            )),
            decoded: DECODED,
            max_download_bytes: 64 * MIB,
        }
    }
}

type Download = dyn Fn(&str, &Path, u64) -> io::Result<TemporaryFile> + Send + Sync;

struct Failure {
    retry_at: Instant,
    message: String,
}

struct Queue {
    epoch: u64,
    pending: HashSet<String>,
    failures: MemoryCache<Failure>,
    transient: MemoryCache<TemporaryFile>,
}

struct Shared {
    disk: Arc<Cache>,
    temporary: PathBuf,
    max_download: u64,
    queue: Mutex<Queue>,
    download: Box<Download>,
    _staging_lock: fs::File,
}

pub struct Images {
    shared: Arc<Shared>,
    sender: SyncSender<(String, u64)>,
    decoded: Limits,
}

impl Images {
    pub fn open(settings: Settings) -> io::Result<Self> {
        Self::with_downloader(settings, super::stage_download)
    }

    fn with_downloader(
        settings: Settings,
        downloader: impl Fn(&str, &Path, u64) -> io::Result<TemporaryFile> + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let disk = Arc::new(Cache::open(settings.disk)?);
        disk.budget(GROUP)?;
        let temporary = settings.temporary.join("ffcrate-image-staging-v1");
        fs::create_dir_all(&temporary)?;
        let temporary = fs::canonicalize(temporary)?;
        let staging_lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(temporary.join(".lock"))?;
        staging_lock.try_lock().map_err(io::Error::from)?;
        for file in fs::read_dir(&temporary)? {
            let file = file?;
            let name = file.file_name();
            if file.file_type()?.is_file()
                && name
                    .to_str()
                    .is_some_and(|name| name.starts_with(".ffcrate-") && name.ends_with(".tmp"))
            {
                fs::remove_file(file.path())?;
            }
        }
        let max_download = settings.max_download_bytes;
        let shared = Arc::new(Shared {
            disk,
            temporary,
            max_download,
            queue: Mutex::new(Queue {
                epoch: 0,
                pending: HashSet::new(),
                failures: MemoryCache::new(Limits {
                    max_item_bytes: None,
                    max_total_bytes: Some(1024),
                }),
                transient: MemoryCache::new(Limits {
                    max_item_bytes: Some(max_download),
                    max_total_bytes: Some(max_download),
                }),
            }),
            download: Box::new(downloader),
            _staging_lock: staging_lock,
        });
        let (sender, receiver) = mpsc::sync_channel::<(String, u64)>(64);
        let worker = Arc::downgrade(&shared);
        std::thread::Builder::new()
            .name("ffcrate-images".into())
            .spawn(move || {
                while let Ok((url, epoch)) = receiver.recv() {
                    let Some(shared) = worker.upgrade() else {
                        break;
                    };
                    shared.fetch(url, epoch);
                }
            })?;
        Ok(Self {
            shared,
            sender,
            decoded: settings.decoded,
        })
    }

    pub fn disk(&self) -> &Arc<Cache> {
        &self.shared.disk
    }

    pub fn decoded_limits(&self) -> Limits {
        self.decoded
    }

    pub fn clear(&self) -> io::Result<u64> {
        let mut queue = self
            .shared
            .queue
            .lock()
            .map_err(|_| io::Error::other("image queue poisoned"))?;
        queue.epoch += 1;
        queue.pending.clear();
        queue.transient.clear();
        queue.failures.clear();
        clear_decoded();
        self.shared.disk.clear(GROUP)
    }

    pub fn error(&self, url: &str) -> Option<String> {
        let mut queue = self.shared.queue.lock().ok()?;
        Some(queue.failures.get(url)?.message.clone())
    }

    /// Return a local asset path or queue the URL for a later frame.
    pub fn resolve<'a>(&self, source: &'a str) -> Option<Cow<'a, str>> {
        if !source.starts_with("https://") {
            return local_path(source);
        }
        let mut queue = self.shared.queue.lock().ok()?;
        if let Some(path) = queue.transient.get(source) {
            return Some(Cow::Owned(path.path().to_string_lossy().into_owned()));
        }
        if let Ok(Some(entry)) = self.shared.disk.access(GROUP, source) {
            queue.failures.remove(source);
            return Some(Cow::Owned(entry.path.to_string_lossy().into_owned()));
        }
        if queue
            .failures
            .get(source)
            .is_some_and(|failure| Instant::now() < failure.retry_at)
        {
            return None;
        }
        if !queue.pending.contains(source)
            && self
                .sender
                .try_send((source.to_owned(), queue.epoch))
                .is_ok()
        {
            queue.pending.insert(source.to_owned());
        }
        None
    }
}

impl Shared {
    fn fetch(&self, url: String, epoch: u64) {
        if self.queue.lock().map_or(true, |queue| queue.epoch != epoch) {
            return;
        }
        let pending = (self.download)(&url, &self.temporary, self.max_download);
        let Ok(mut queue) = self.queue.lock() else {
            return;
        };
        if queue.epoch != epoch {
            return;
        }
        let outcome = pending.and_then(|stage| self.downloaded(&url, stage));
        queue.pending.remove(&url);
        match outcome {
            Ok(None) => {
                queue.failures.remove(&url);
            }
            Ok(Some((file, bytes))) => {
                queue.failures.remove(&url);
                let _ = queue.transient.insert(url, file, bytes);
            }
            Err(error) => {
                let _ = queue.failures.insert(
                    url,
                    Failure {
                        retry_at: Instant::now() + Duration::from_secs(15),
                        message: error.to_string(),
                    },
                    1,
                );
            }
        }
        UPDATE.fetch_add(1, Ordering::Relaxed);
    }

    fn downloaded(
        &self,
        url: &str,
        stage: TemporaryFile,
    ) -> io::Result<Option<(TemporaryFile, u64)>> {
        let source = fs::File::open(stage.path())?;
        let bytes = source.metadata()?.len();
        if bytes > self.disk.budget(GROUP)? {
            return Ok(Some((stage, bytes)));
        }
        match self.disk.put(GROUP, url, source)? {
            Admission::Stored(_) => Ok(None),
            Admission::TooLarge => Ok(Some((stage, bytes))),
        }
    }
}

pub fn configure(settings: Settings) -> io::Result<Arc<Images>> {
    let mut active = ACTIVE
        .write()
        .map_err(|_| io::Error::other("image settings poisoned"))?;
    if active.is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "image cache is already configured",
        ));
    }
    let images = Arc::new(Images::open(settings)?);
    *active = Some(images.clone());
    UPDATE.fetch_add(1, Ordering::Relaxed);
    Ok(images)
}

pub fn active() -> Option<Arc<Images>> {
    ACTIVE.read().ok()?.clone()
}

pub fn resolve(source: &str) -> Option<Cow<'_, str>> {
    if !source.starts_with("https://") {
        return local_path(source);
    }
    active()?.resolve(source)
}

fn local_path(source: &str) -> Option<Cow<'_, str>> {
    if source.starts_with("file://") {
        let file = ffcrate_files::File::from_uri(source).ok()?;
        return Some(Cow::Owned(file.path().to_str()?.to_owned()));
    }
    Some(Cow::Borrowed(source))
}

pub fn decoded_limits() -> Limits {
    active().map_or(DECODED, |images| images.decoded_limits())
}

pub fn clear_decoded() {
    DECODED_EPOCH.fetch_add(1, Ordering::Relaxed);
    UPDATE.fetch_add(1, Ordering::Relaxed);
}

pub fn decoded_epoch() -> u64 {
    DECODED_EPOCH
        .load(Ordering::Relaxed)
        .wrapping_add(active().map_or(0, |images| images.disk().invalidation()))
}

/// Feed this to the host's tick to repaint after a network request or cache cleanup.
pub fn revision() -> u64 {
    UPDATE
        .load(Ordering::Relaxed)
        .wrapping_add(active().map_or(0, |images| images.disk().revision()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, sync::mpsc, thread, time::SystemTime};

    #[test]
    fn repeated_image_access_changes_eviction_order() {
        let unique = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ffcrate-image-lru-{unique}"));
        let mut settings = Settings::new(&dir);
        settings.disk.groups[0].limits.max_total_bytes = Some(2);
        let images = Images::with_downloader(settings, |_, _, _| {
            Err(io::Error::other("unexpected network access"))
        })
        .unwrap();
        let a = "https://test.invalid/a";
        let b = "https://test.invalid/b";
        let c = "https://test.invalid/c";
        images.disk().put(GROUP, a, &b"a"[..]).unwrap();
        images.disk().put(GROUP, b, &b"b"[..]).unwrap();
        assert!(images.resolve(a).is_some());
        assert!(images.resolve(b).is_some());
        assert!(images.resolve(a).is_some());
        images.disk().put(GROUP, c, &b"c"[..]).unwrap();
        let keys = images
            .disk()
            .entries(GROUP)
            .unwrap()
            .into_iter()
            .map(|entry| entry.key)
            .collect::<Vec<_>>();
        assert_eq!(keys, [a, c]);
        drop(images);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn clearing_drops_older_requests_and_oversized_images_are_transient() {
        let unique = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ffcrate-images-{unique}"));
        let mut settings = Settings::new(&dir);
        settings.disk.groups[0].limits = Limits {
            max_item_bytes: Some(3),
            max_total_bytes: Some(8),
        };
        let (started, started_rx) = mpsc::channel();
        let (proceed, gate) = mpsc::channel();
        let gate = Mutex::new(gate);
        let images = Images::with_downloader(settings, move |url, directory, _| {
            if url.ends_with("old") {
                started.send(()).unwrap();
                gate.lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(4))
                    .unwrap();
            }
            let (pending, mut file) = TemporaryFile::create_in(directory)?;
            file.write_all(if url.ends_with("large") {
                b"abcdef"
            } else {
                b"abc"
            })?;
            Ok(pending)
        })
        .unwrap();
        assert!(images.resolve("https://test.invalid/old").is_none());
        started_rx.recv_timeout(Duration::from_secs(4)).unwrap();
        assert_eq!(images.clear().unwrap(), 0);
        proceed.send(()).unwrap();
        let url = "https://test.invalid/large";
        let start = Instant::now();
        let path = loop {
            if let Some(file) = images.resolve(url) {
                break file;
            }
            assert!(
                start.elapsed() < Duration::from_secs(4),
                "image worker timed out"
            );
            thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(fs::read(path.as_ref()).unwrap(), b"abcdef");
        assert_eq!(images.disk().total_bytes().unwrap(), 0);
        assert!(
            images
                .disk()
                .get(GROUP, "https://test.invalid/old")
                .unwrap()
                .is_none()
        );
        images.clear().unwrap();
        assert!(!Path::new(path.as_ref()).exists());
        drop(images);
        fs::remove_dir_all(dir).unwrap();
    }
}
