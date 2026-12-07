//! Synchronous typed values in a memory-mapped append-only log. One store holds the writer lock.
use ffcrate_files::TemporaryFile;
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{Ordering, fence},
        mpsc::{self, Receiver, Sender},
    },
};

mod mapping;
use mapping::Mapping;

const MAGIC: &[u8; 8] = b"FFKV\0\0\0\x01";
const INITIAL_BYTES: usize = 4096;
const FRAME_HEADER: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Durability {
    Buffered,
    Sync,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub durability: Durability,
    pub max_file_bytes: usize,
    pub max_record_bytes: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            durability: Durability::Buffered,
            max_file_bytes: 256 * 1024 * 1024,
            max_record_bytes: 16 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value<'a> {
    Bool(bool),
    Integer(i64),
    Float(f64),
    Text(&'a str),
    Bytes(&'a [u8]),
}

#[derive(Clone, Copy, Debug)]
pub enum Edit<'a> {
    Set(&'a str, Value<'a>),
    Remove(&'a str),
    Clear,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Change {
    Keys(Vec<String>),
    Clear,
}

#[derive(Clone, Copy)]
struct Span {
    kind: u8,
    start: usize,
    len: usize,
}

pub struct Store {
    mapping: Mapping,
    file: File,
    _lock: File,
    path: PathBuf,
    options: Options,
    entries: HashMap<String, Span>,
    used: usize,
    buffer: Vec<u8>,
    subscribers: Vec<Sender<Change>>,
}

/// A lock-per-operation store for independent processes. Use Store for a long-lived hot cache.
#[derive(Clone, Debug)]
pub struct SharedStore {
    path: PathBuf,
    options: Options,
}

impl SharedStore {
    pub fn new(path: impl Into<PathBuf>, options: Options) -> Self {
        Self {
            path: path.into(),
            options,
        }
    }

    /// Serialize access across participating processes. The closure receives the latest values.
    pub fn with<T>(&self, operation: impl FnOnce(&mut Store) -> io::Result<T>) -> io::Result<T> {
        let mut store = Store::open_mode(&self.path, self.options, true)?;
        operation(&mut store)
    }
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::open_with(path, Options::default())
    }

    pub fn open_with(path: impl AsRef<Path>, options: Options) -> io::Result<Self> {
        Self::open_mode(path.as_ref(), options, false)
    }

    fn open_mode(path: &Path, options: Options, wait: bool) -> io::Result<Self> {
        if options.max_file_bytes < INITIAL_BYTES || options.max_record_bytes < 4 {
            return Err(input("invalid storage limits"));
        }
        let path = path.to_path_buf();
        let mut lock_path = path.as_os_str().to_owned();
        lock_path.push(".lock");
        let lock = open_file(Path::new(&lock_path))?;
        if wait {
            lock.lock()?;
        } else {
            lock.try_lock().map_err(io::Error::from)?;
        }
        let file = open_file(&path)?;
        let size =
            usize::try_from(file.metadata()?.len()).map_err(|_| input("storage is too large"))?;
        if size != 0 && size < MAGIC.len() {
            return Err(corrupt("incomplete storage header"));
        }
        if size > options.max_file_bytes {
            return Err(input("storage exceeds its configured file limit"));
        }
        if size == 0 {
            file.set_len(INITIAL_BYTES as u64)?;
        }
        let mut mapping = Mapping::new(&file, if size == 0 { INITIAL_BYTES } else { size })?;
        if size == 0 || mapping.bytes().iter().all(|byte| *byte == 0) {
            mapping.bytes_mut()[..MAGIC.len()].copy_from_slice(MAGIC);
            mapping.sync(MAGIC.len())?;
            file.sync_data()?;
        }
        let (entries, used) = recover(&mut mapping, options.max_record_bytes)?;
        Ok(Self {
            mapping,
            file,
            _lock: lock,
            path,
            options,
            entries,
            used,
            buffer: Vec::new(),
            subscribers: Vec::new(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    pub fn get(&self, key: &str) -> Option<Value<'_>> {
        let span = *self.entries.get(key)?;
        let bytes = &self.mapping.bytes()[span.start..span.start + span.len];
        match span.kind {
            1 => Some(Value::Bool(bytes[0] == 1)),
            2 => Some(Value::Integer(i64::from_le_bytes(bytes.try_into().ok()?))),
            3 => Some(Value::Float(f64::from_le_bytes(bytes.try_into().ok()?))),
            4 => Some(Value::Text(std::str::from_utf8(bytes).ok()?)),
            5 => Some(Value::Bytes(bytes)),
            _ => None,
        }
    }

    pub fn subscribe(&mut self) -> Receiver<Change> {
        let (sender, receiver) = mpsc::channel();
        self.subscribers.push(sender);
        receiver
    }

    pub fn set(&mut self, key: &str, value: Value<'_>) -> io::Result<()> {
        if self.get(key) == Some(value) {
            return Ok(());
        }
        self.apply([Edit::Set(key, value)])
    }

    pub fn remove(&mut self, key: &str) -> io::Result<bool> {
        let found = self.entries.contains_key(key);
        if found {
            self.apply([Edit::Remove(key)])?;
        }
        Ok(found)
    }

    pub fn clear(&mut self) -> io::Result<()> {
        self.apply([Edit::Clear])
    }

    /// Commit a batch under one checksum. Readers never observe only part of a batch.
    pub fn apply<'a>(&mut self, edits: impl IntoIterator<Item = Edit<'a>>) -> io::Result<()> {
        let mut count = 0_u32;
        self.buffer.clear();
        self.buffer.extend_from_slice(&[0; 4]);
        for edit in edits {
            encode(&mut self.buffer, edit, self.options.max_record_bytes)?;
            count = count
                .checked_add(1)
                .ok_or_else(|| input("too many changes"))?;
        }
        if count == 0 {
            return Ok(());
        }
        self.buffer[..4].copy_from_slice(&count.to_le_bytes());
        let length = u32::try_from(self.buffer.len()).map_err(|_| input("record is too large"))?;
        let frame = FRAME_HEADER + self.buffer.len();
        if self.used.saturating_add(frame) > self.options.max_file_bytes {
            self.compact()?;
        }
        let end = self
            .used
            .checked_add(frame)
            .ok_or_else(|| input("storage limit exceeded"))?;
        self.ensure_capacity(end)?;
        let start = self.used;
        let bytes = self.mapping.bytes_mut();
        let rest = bytes.len() - end;
        bytes[end..end + FRAME_HEADER.min(rest)].fill(0);
        bytes[start + FRAME_HEADER..end].copy_from_slice(&self.buffer);
        bytes[start + 4..start + 8].copy_from_slice(&crc32(&self.buffer).to_le_bytes());
        fence(Ordering::Release);
        bytes[start..start + 4].copy_from_slice(&length.to_le_bytes());
        if self.options.durability == Durability::Sync
            && let Err(error) = self.mapping.sync(end).and_then(|()| self.file.sync_data())
        {
            self.mapping.bytes_mut()[start..end].fill(0);
            let _ = self.mapping.sync(end);
            return Err(error);
        }
        let change = replay(
            &mut self.entries,
            &self.buffer,
            start + FRAME_HEADER,
            !self.subscribers.is_empty(),
        )?;
        self.used = end;
        if let Some(change) = change {
            self.subscribers
                .retain(|subscriber| subscriber.send(change.clone()).is_ok());
        }
        Ok(())
    }

    /// Wait for preceding changes to reach the filesystem.
    pub fn sync(&self) -> io::Result<()> {
        self.mapping.sync(self.used)?;
        self.file.sync_data()
    }

    /// Copy a compact and independently openable snapshot to a fresh path.
    pub fn backup(&self, destination: impl AsRef<Path>) -> io::Result<()> {
        let destination = destination.as_ref();
        let mut lock_name = destination.as_os_str().to_owned();
        lock_name.push(".lock");
        let lock = open_file(Path::new(&lock_name))?;
        lock.try_lock().map_err(io::Error::from)?;
        if destination.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "backup destination exists",
            ));
        }
        let (pending, mut file) = self.snapshot(destination)?;
        file.flush()?;
        drop(file);
        pending.persist(destination)
    }

    /// Remove stale records with an atomic replacement of the data file.
    pub fn compact(&mut self) -> io::Result<()> {
        let (pending, file) = self.snapshot(&self.path)?;
        let size = file.metadata()?.len() as usize;
        let mut mapping = Mapping::new(&file, size)?;
        let (entries, used) = recover(&mut mapping, self.options.max_record_bytes)?;
        #[cfg(windows)]
        mapping::replace_mapped_file(pending.path(), &self.path)?;
        #[cfg(not(windows))]
        pending.persist(&self.path)?;
        self.mapping = mapping;
        self.file = file;
        self.entries = entries;
        self.used = used;
        Ok(())
    }

    fn snapshot(&self, destination: &Path) -> io::Result<(TemporaryFile, File)> {
        let parent = destination
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let (pending, mut file) = TemporaryFile::create_in(parent)?;
        file.write_all(MAGIC)?;
        let mut used = MAGIC.len();
        let mut buffer = Vec::new();
        for key in self.entries.keys() {
            let value = self
                .get(key)
                .ok_or_else(|| corrupt("invalid in-memory storage index"))?;
            buffer.clear();
            buffer.extend_from_slice(&1_u32.to_le_bytes());
            encode(
                &mut buffer,
                Edit::Set(key, value),
                self.options.max_record_bytes,
            )?;
            let length = u32::try_from(buffer.len()).map_err(|_| input("record is too large"))?;
            used = used
                .checked_add(FRAME_HEADER + buffer.len())
                .ok_or_else(|| input("snapshot is too large"))?;
            if used > self.options.max_file_bytes {
                return Err(input("snapshot is too large"));
            }
            file.write_all(&length.to_le_bytes())?;
            file.write_all(&crc32(&buffer).to_le_bytes())?;
            file.write_all(&buffer)?;
        }
        file.set_len(
            used.next_multiple_of(INITIAL_BYTES)
                .min(self.options.max_file_bytes) as u64,
        )?;
        file.sync_all()?;
        Ok((pending, file))
    }

    fn ensure_capacity(&mut self, required: usize) -> io::Result<()> {
        let size = self.mapping.bytes().len();
        if required <= size {
            return Ok(());
        }
        if required > self.options.max_file_bytes {
            return Err(input("storage file limit reached, compact before writing"));
        }
        let capacity = size
            .saturating_mul(2)
            .max(required)
            .min(self.options.max_file_bytes);
        #[cfg(not(windows))]
        self.file.set_len(capacity as u64)?;
        self.mapping = Mapping::new(&self.file, capacity)?;
        Ok(())
    }
}

fn open_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn encode(buffer: &mut Vec<u8>, edit: Edit<'_>, limit: usize) -> io::Result<()> {
    let (key, value) = match edit {
        Edit::Set(key, value) => (key, Some(value)),
        Edit::Remove(key) => (key, None),
        Edit::Clear => {
            if buffer.len().saturating_add(7) > limit {
                return Err(input("record is too large"));
            }
            buffer.extend_from_slice(&[6, 0, 0, 0, 0, 0, 0]);
            return Ok(());
        }
    };
    let key_len = u16::try_from(key.len())
        .ok()
        .filter(|len| *len != 0)
        .ok_or_else(|| input("invalid key length"))?;
    let numeric;
    let (kind, bytes): (u8, &[u8]) = match value {
        None => (0, &[]),
        Some(Value::Bool(value)) => (1, if value { &[1] } else { &[0] }),
        Some(Value::Integer(value)) => {
            numeric = value.to_le_bytes();
            (2, &numeric)
        }
        Some(Value::Float(value)) => {
            numeric = value.to_le_bytes();
            (3, &numeric)
        }
        Some(Value::Text(value)) => (4, value.as_bytes()),
        Some(Value::Bytes(value)) => (5, value),
    };
    let length = u32::try_from(bytes.len()).map_err(|_| input("value is too large"))?;
    if buffer
        .len()
        .saturating_add(7 + key.len())
        .saturating_add(bytes.len())
        > limit
    {
        return Err(input("record is too large"));
    }
    buffer.push(kind);
    buffer.extend_from_slice(&key_len.to_le_bytes());
    buffer.extend_from_slice(&length.to_le_bytes());
    buffer.extend_from_slice(key.as_bytes());
    buffer.extend_from_slice(bytes);
    Ok(())
}

fn recover(mapping: &mut Mapping, max_record: usize) -> io::Result<(HashMap<String, Span>, usize)> {
    let bytes = mapping.bytes();
    if !bytes.starts_with(MAGIC) {
        return Err(corrupt("unrecognized storage format"));
    }
    let mut used = MAGIC.len();
    let mut entries = HashMap::new();
    while bytes.len() - used >= FRAME_HEADER {
        let length = get_u32(&bytes[used..])? as usize;
        if length == 0 {
            break;
        }
        let start = used + FRAME_HEADER;
        let end = start.saturating_add(length);
        if length > max_record || end > bytes.len() {
            return Err(corrupt("invalid storage record length"));
        }
        let sum = get_u32(&bytes[used + 4..])?;
        if sum != crc32(&bytes[start..end]) {
            if bytes[end..].iter().all(|byte| *byte == 0) {
                mapping.bytes_mut()[used..end].fill(0);
                break;
            }
            return Err(corrupt("checksum mismatch inside storage log"));
        }
        replay(&mut entries, &bytes[start..end], start, false)?;
        used = end;
    }
    Ok((entries, used))
}

fn replay(
    index: &mut HashMap<String, Span>,
    bytes: &[u8],
    start: usize,
    observe: bool,
) -> io::Result<Option<Change>> {
    let count = get_u32(bytes)?;
    let mut offset = 4;
    let mut change = observe.then(|| Change::Keys(Vec::new()));
    for _ in 0..count {
        let header = bytes
            .get(offset..offset + 7)
            .ok_or_else(|| corrupt("incomplete storage operation"))?;
        let kind = header[0];
        let key_len = u16::from_le_bytes([header[1], header[2]]) as usize;
        let len = get_u32(&header[3..])? as usize;
        let key_start = offset + 7;
        let value_start = key_start + key_len;
        offset = value_start
            .checked_add(len)
            .ok_or_else(|| corrupt("invalid value length"))?;
        let key = bytes
            .get(key_start..value_start)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .ok_or_else(|| corrupt("invalid key"))?;
        let value = bytes
            .get(value_start..offset)
            .ok_or_else(|| corrupt("incomplete value"))?;
        if kind == 6 && key.is_empty() && value.is_empty() {
            index.clear();
            change = observe.then_some(Change::Clear);
            continue;
        }
        if key.is_empty()
            || !match kind {
                0 => value.is_empty(),
                1 => matches!(value, [0] | [1]),
                2 | 3 => len == 8,
                4 => std::str::from_utf8(value).is_ok(),
                5 => true,
                _ => false,
            }
        {
            return Err(corrupt("invalid storage operation"));
        }
        if kind == 0 {
            index.remove(key);
        } else {
            let span = Span {
                kind,
                start: start + value_start,
                len,
            };
            if let Some(previous) = index.get_mut(key) {
                *previous = span;
            } else {
                index.insert(key.to_owned(), span);
            }
        }
        if let Some(Change::Keys(keys)) = &mut change {
            keys.push(key.to_owned());
        }
    }
    if offset != bytes.len() {
        return Err(corrupt("unexpected data at the end of a record"));
    }
    Ok(change)
}

fn get_u32(bytes: &[u8]) -> io::Result<u32> {
    bytes
        .first_chunk()
        .copied()
        .map(u32::from_le_bytes)
        .ok_or_else(|| corrupt("incomplete record header"))
}

fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < table.len() {
            let mut crc = i as u32;
            let mut bit = 0;
            while bit < 8 {
                crc = (crc >> 1) ^ (0xedb88320_u32 & (crc & 1).wrapping_neg());
                bit += 1;
            }
            table[i] = crc;
            i += 1;
        }
        table
    };
    !bytes.iter().fold(u32::MAX, |crc, byte| {
        (crc >> 8) ^ TABLE[((crc as u8) ^ byte) as usize]
    })
}

fn input(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn corrupt(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
