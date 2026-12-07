//! Grouped disk cache with byte limits, persistent access times and LRU eviction.
use ffcrate_files::{File as LocalFile, TemporaryFile};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs::{self, File, FileTimes, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime},
};

mod memory;
pub use memory::MemoryCache;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    pub max_item_bytes: Option<u64>,
    pub max_total_bytes: Option<u64>,
}

impl Limits {
    fn item_budget(self) -> u64 {
        self.max_item_bytes
            .unwrap_or(u64::MAX)
            .min(self.max_total_bytes.unwrap_or(u64::MAX))
    }
}

#[derive(Clone, Debug)]
pub struct GroupConfig {
    pub name: String,
    pub limits: Limits,
    pub directory: Option<PathBuf>,
}

impl GroupConfig {
    pub fn new(name: impl Into<String>, limits: Limits) -> Self {
        Self {
            name: name.into(),
            limits,
            directory: None,
        }
    }

    pub fn directory(mut self, path: impl Into<PathBuf>) -> Self {
        self.directory = Some(path.into());
        self
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub directory: PathBuf,
    pub max_total_bytes: Option<u64>,
    pub groups: Vec<GroupConfig>,
}

impl Config {
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
            max_total_bytes: None,
            groups: Vec::new(),
        }
    }

    pub fn max_total_bytes(mut self, bytes: u64) -> Self {
        self.max_total_bytes = Some(bytes);
        self
    }

    pub fn group(mut self, group: GroupConfig) -> Self {
        self.groups.push(group);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupStats {
    pub name: String,
    pub directory: PathBuf,
    pub files: usize,
    pub bytes: u64,
    pub limits: Limits,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub bytes: u64,
    pub last_access: SystemTime,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Admission {
    Stored(Entry),
    TooLarge,
}

#[derive(Default)]
struct Index {
    entries: HashMap<String, Entry>,
    by_access: BTreeSet<(SystemTime, String)>,
    bytes: u64,
}

impl Index {
    fn remove(&mut self, key: &str) -> Option<Entry> {
        let old = self.entries.remove(key)?;
        self.bytes -= old.bytes;
        self.by_access.remove(&(old.last_access, old.key.clone()));
        Some(old)
    }

    fn insert(&mut self, entry: Entry) {
        self.remove(&entry.key);
        self.bytes += entry.bytes;
        self.by_access
            .insert((entry.last_access, entry.key.clone()));
        self.entries.insert(entry.key.clone(), entry);
    }
}

struct Group {
    dir: PathBuf,
    limits: Limits,
    index: Index,
    _lock: File,
}

struct State {
    groups: BTreeMap<String, Group>,
    access: SystemTime,
}

pub struct Cache {
    state: Mutex<State>,
    max_total_bytes: Option<u64>,
    revision: AtomicU64,
    invalidation: AtomicU64,
}

impl Cache {
    pub fn open(config: Config) -> io::Result<Self> {
        let mut groups = BTreeMap::new();
        let mut access = SystemTime::UNIX_EPOCH;
        for spec in config.groups {
            if !valid_group(&spec.name) || groups.contains_key(&spec.name) {
                return Err(invalid("invalid or duplicate cache group"));
            }
            let dir = spec
                .directory
                .unwrap_or_else(|| config.directory.clone())
                .join("ffcrate-cache-v1")
                .join(&spec.name);
            fs::create_dir_all(&dir)?;
            let dir = dir.canonicalize()?;
            let lock = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(dir.join(".lock"))?;
            lock.try_lock().map_err(io::Error::from)?;
            let mut group = Group {
                dir,
                limits: spec.limits,
                index: Index::default(),
                _lock: lock,
            };
            group.load(&mut access)?;
            group.enforce_limit()?;
            groups.insert(spec.name, group);
        }
        let mut state = State { groups, access };
        state.enforce_limit(config.max_total_bytes)?;
        Ok(Self {
            state: Mutex::new(state),
            max_total_bytes: config.max_total_bytes,
            revision: AtomicU64::new(0),
            invalidation: AtomicU64::new(0),
        })
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    /// Updates when a cached path may refer to different bytes or may have been removed.
    pub fn invalidation(&self) -> u64 {
        self.invalidation.load(Ordering::Relaxed)
    }

    pub fn total_bytes(&self) -> io::Result<u64> {
        Ok(self.state()?.total_bytes())
    }

    pub fn stats(&self) -> io::Result<Vec<GroupStats>> {
        Ok(self
            .state()?
            .groups
            .iter()
            .map(|(name, group)| GroupStats {
                name: name.clone(),
                directory: group.dir.clone(),
                files: group.index.entries.len(),
                bytes: group.index.bytes,
                limits: group.limits,
            })
            .collect())
    }

    /// A snapshot in LRU order, oldest access first.
    pub fn entries(&self, group: &str) -> io::Result<Vec<Entry>> {
        let state = self.state()?;
        let group = state.group(group)?;
        Ok(group
            .index
            .by_access
            .iter()
            .map(|(_, key)| group.index.entries[key].clone())
            .collect())
    }

    pub fn budget(&self, group: &str) -> io::Result<u64> {
        Ok(self
            .state()?
            .group(group)?
            .limits
            .item_budget()
            .min(self.max_total_bytes.unwrap_or(u64::MAX)))
    }

    pub fn get(&self, group: &str, key: &str) -> io::Result<Option<(Entry, File)>> {
        let mut state = self.state()?;
        let time = state.next_access();
        state.group_mut(group)?.get(key, time)
    }

    /// The returned path is valid until the entry is removed, replaced or evicted.
    pub fn access(&self, group: &str, key: &str) -> io::Result<Option<Entry>> {
        Ok(self.get(group, key)?.map(|(entry, _)| entry))
    }

    /// Stream and validate a replacement before publishing it to readers.
    pub fn put(&self, group: &str, key: &str, mut reader: impl Read) -> io::Result<Admission> {
        if key.is_empty() || key.len() > 65_536 {
            return Err(invalid("invalid cache key length"));
        }
        let budget = self.budget(group)?;
        let staging = self.state()?.group(group)?.dir.clone();
        let (pending, mut file) = TemporaryFile::create_in(&staging)?;
        let size = io::copy(
            &mut reader.by_ref().take(budget.saturating_add(1)),
            &mut file,
        )?;
        if size > budget {
            return Ok(Admission::TooLarge);
        }
        let mut state = self.state()?;
        let time = state.next_access();
        let group = state.group_mut(group)?;
        let dir = group.dir.join(id(key));
        match fs::create_dir(&dir) {
            Ok(()) => {
                if let Err(error) = LocalFile::new(dir.join("key")).write(key) {
                    let _ = fs::remove_dir(&dir);
                    return Err(error);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                if fs::symlink_metadata(&dir)?.file_type().is_symlink()
                    || fs::read_to_string(dir.join("key"))? != key
                {
                    return Err(invalid("cache key collision or invalid cache entry"));
                }
            }
            Err(error) => return Err(error),
        }
        file.set_times(FileTimes::new().set_modified(time))?;
        drop(file);
        let entry = Entry {
            key: key.to_owned(),
            bytes: size,
            last_access: time,
            path: dir.join("data"),
        };
        pending.persist(&entry.path)?;
        let changed = group.index.entries.contains_key(key);
        group.index.insert(entry.clone());
        self.revision.fetch_add(1, Ordering::Relaxed);
        let eviction = group.enforce_limit().and_then(|local| {
            state
                .enforce_limit(self.max_total_bytes)
                .map(|total| local || total)
        });
        if changed || !matches!(eviction, Ok(false)) {
            self.invalidation.fetch_add(1, Ordering::Relaxed);
        }
        eviction?;
        Ok(Admission::Stored(entry))
    }

    pub fn remove(&self, group: &str, key: &str) -> io::Result<bool> {
        let mut state = self.state()?;
        let group = state.group_mut(group)?;
        let removed = group.remove(key);
        if matches!(removed, Ok(true))
            || (removed.is_err() && !group.index.entries.contains_key(key))
        {
            self.invalidation.fetch_add(1, Ordering::Relaxed);
            self.revision.fetch_add(1, Ordering::Relaxed);
        }
        removed
    }

    pub fn clear(&self, group: &str) -> io::Result<u64> {
        let mut state = self.state()?;
        let group = state.group_mut(group)?;
        self.invalidation.fetch_add(1, Ordering::Relaxed);
        self.revision.fetch_add(1, Ordering::Relaxed);
        group.clear()
    }

    pub fn clear_all(&self) -> io::Result<u64> {
        let mut state = self.state()?;
        self.invalidation.fetch_add(1, Ordering::Relaxed);
        self.revision.fetch_add(1, Ordering::Relaxed);
        state
            .groups
            .values_mut()
            .try_fold(0, |bytes, group| Ok(bytes + group.clear()?))
    }

    fn state(&self) -> io::Result<MutexGuard<'_, State>> {
        self.state
            .lock()
            .map_err(|_| io::Error::other("cache index lock poisoned"))
    }
}

impl State {
    fn group(&self, name: &str) -> io::Result<&Group> {
        self.groups
            .get(name)
            .ok_or_else(|| invalid("unknown cache group"))
    }

    fn group_mut(&mut self, name: &str) -> io::Result<&mut Group> {
        self.groups
            .get_mut(name)
            .ok_or_else(|| invalid("unknown cache group"))
    }

    fn next_access(&mut self) -> SystemTime {
        self.access = SystemTime::now().max(self.access + Duration::from_micros(1));
        self.access
    }

    fn total_bytes(&self) -> u64 {
        self.groups.values().map(|group| group.index.bytes).sum()
    }

    fn enforce_limit(&mut self, max: Option<u64>) -> io::Result<bool> {
        let Some(max) = max else { return Ok(false) };
        let mut evicted = false;
        while self.total_bytes() > max {
            let oldest = self
                .groups
                .iter_mut()
                .filter_map(|(_, group)| Some((group.index.by_access.first()?.clone(), group)))
                .min_by_key(|((time, _), _)| *time);
            let Some(((_, key), group)) = oldest else {
                break;
            };
            group.remove(&key)?;
            evicted = true;
        }
        Ok(evicted)
    }
}

impl Group {
    fn load(&mut self, access: &mut SystemTime) -> io::Result<()> {
        for child in fs::read_dir(&self.dir)? {
            let child = child?;
            let name = child.file_name();
            let Some(name) = name.to_str() else { continue };
            if child.file_type()?.is_file()
                && name.starts_with(".ffcrate-")
                && name.ends_with(".tmp")
            {
                remove_file(&child.path())?;
                continue;
            }
            if !child.file_type()?.is_dir()
                || name.len() != 32
                || !name.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                continue;
            }
            let dir = child.path();
            let key_path = dir.join("key");
            let meta = match fs::symlink_metadata(&key_path) {
                Ok(meta) if meta.is_file() && meta.len() <= 65_536 => meta,
                Ok(_) => continue,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    let _ = fs::remove_dir(&dir);
                    continue;
                }
                Err(error) => return Err(error),
            };
            if meta.len() == 0 {
                continue;
            }
            let key = fs::read_to_string(key_path)?;
            if id(&key) != name {
                continue;
            }
            let path = dir.join("data");
            let metadata = match fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_file() => meta,
                Ok(_) => continue,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    remove_file(&dir.join("key"))?;
                    let _ = fs::remove_dir(&dir);
                    continue;
                }
                Err(error) => return Err(error),
            };
            if metadata.len() > self.limits.item_budget() {
                self.index.insert(Entry {
                    key: key.clone(),
                    bytes: metadata.len(),
                    last_access: metadata.modified()?,
                    path,
                });
                self.remove(&key)?;
                continue;
            }
            let last_access = metadata.modified()?;
            *access = (*access).max(last_access);
            self.index.insert(Entry {
                key,
                bytes: metadata.len(),
                last_access,
                path,
            });
        }
        Ok(())
    }

    fn get(&mut self, key: &str, time: SystemTime) -> io::Result<Option<(Entry, File)>> {
        let Some(mut entry) = self.index.entries.get(key).cloned() else {
            return Ok(None);
        };
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.access_mode(0x8000_0100); // GENERIC_READ | FILE_WRITE_ATTRIBUTES
        }
        let file = match options.open(&entry.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.remove(key)?;
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        file.set_times(FileTimes::new().set_modified(time))?;
        entry.last_access = time;
        self.index.insert(entry.clone());
        Ok(Some((entry, file)))
    }

    fn remove(&mut self, key: &str) -> io::Result<bool> {
        let Some(entry) = self.index.entries.get(key) else {
            return Ok(false);
        };
        remove_file(&entry.path)?;
        let dir = self.dir.join(id(key));
        self.index.remove(key);
        remove_file(&dir.join("key"))?;
        let _ = fs::remove_dir(dir);
        Ok(true)
    }

    fn clear(&mut self) -> io::Result<u64> {
        let bytes = self.index.bytes;
        while let Some(key) = self.index.entries.keys().next().cloned() {
            self.remove(&key)?;
        }
        Ok(bytes)
    }

    fn enforce_limit(&mut self) -> io::Result<bool> {
        let mut evicted = false;
        while self.index.bytes > self.limits.max_total_bytes.unwrap_or(u64::MAX) {
            let Some((_, key)) = self.index.by_access.first().cloned() else {
                break;
            };
            self.remove(&key)?;
            evicted = true;
        }
        Ok(evicted)
    }
}

fn remove_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn valid_group(group: &str) -> bool {
    !group.is_empty()
        && group.len() <= 64
        && group
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
}

fn id(key: &str) -> String {
    let hash = key
        .bytes()
        .fold(0x6c62272e07bb014262b821756295c58d_u128, |hash, byte| {
            (hash ^ u128::from(byte)).wrapping_mul(0x1000000000000000000013b)
        });
    format!("{hash:032x}")
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
