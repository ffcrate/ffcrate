//! Object-based native file access. Constructing a file or directory never creates it.
use std::{
    ffi::OsStr,
    fs,
    io::{self, Read, Seek, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::SystemTime,
};

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct File(PathBuf);

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct Directory(PathBuf);

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Entry {
    File(File),
    Directory(Directory),
    Symlink(PathBuf),
}

#[derive(Clone, Debug)]
pub struct Info {
    pub bytes: u64,
    pub created: Option<SystemTime>,
    pub modified: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
}

impl From<fs::Metadata> for Info {
    fn from(metadata: fs::Metadata) -> Self {
        Self {
            bytes: metadata.len(),
            created: metadata.created().ok(),
            modified: metadata.modified().ok(),
            accessed: metadata.accessed().ok(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Create {
    pub parents: bool,
    pub exist_ok: bool,
}

impl File {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn uri(&self) -> io::Result<String> {
        file_uri(&self.0)
    }

    pub fn from_uri(uri: &str) -> io::Result<Self> {
        uri_path(uri).map(Self)
    }

    pub fn name(&self) -> Option<&OsStr> {
        self.0.file_name()
    }

    pub fn parent(&self) -> Option<Directory> {
        self.0.parent().map(Directory::new)
    }

    pub fn exists(&self) -> bool {
        self.0.is_file()
    }

    pub fn info(&self) -> io::Result<Info> {
        let metadata = fs::metadata(&self.0)?;
        if !metadata.is_file() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file"));
        }
        Ok(metadata.into())
    }

    pub fn create(&self, options: Create) -> io::Result<()> {
        if options.parents {
            fs::create_dir_all(parent(&self.0)?)?;
        }
        let mut open = fs::OpenOptions::new();
        open.write(true);
        if options.exist_ok {
            open.create(true).truncate(false);
        } else {
            open.create_new(true);
        }
        open.open(&self.0).map(drop)
    }

    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        fs::read(&self.0)
    }

    /// Read at most `maximum` bytes, including when a file grows after it is opened.
    pub fn bytes_limited(&self, maximum: usize) -> io::Result<Vec<u8>> {
        let source = fs::File::open(&self.0)?;
        let limit = maximum as u64;
        if source.metadata()?.len() > limit {
            return Err(file_too_large());
        }
        let mut bytes = Vec::new();
        source
            .take(limit.saturating_add(1))
            .read_to_end(&mut bytes)?;
        if bytes.len() > maximum {
            return Err(file_too_large());
        }
        Ok(bytes)
    }

    pub fn text(&self) -> io::Result<String> {
        fs::read_to_string(&self.0)
    }

    pub fn open(&self, mode: OpenMode) -> io::Result<FileHandle> {
        let mut options = fs::OpenOptions::new();
        match mode {
            OpenMode::Read => options.read(true),
            OpenMode::ReadWrite => options.read(true).write(true),
            OpenMode::Append => options.append(true).create(true),
        };
        options.open(&self.0).map(FileHandle)
    }

    pub fn write(&self, bytes: impl AsRef<[u8]>) -> io::Result<()> {
        self.replace_with(|file| file.write_all(bytes.as_ref()))
    }

    /// Stage a replacement beside the destination. An unsuccessful writer leaves the old file intact.
    pub fn replace_with<T>(
        &self,
        write: impl FnOnce(&mut fs::File) -> io::Result<T>,
    ) -> io::Result<T> {
        let (pending, mut file) = TemporaryFile::create_in(parent(&self.0)?)?;
        let result = write(&mut file)?;
        file.sync_all()?;
        drop(file);
        pending.persist(&self.0)?;
        Ok(result)
    }

    pub fn copy_to(&self, to: &File) -> io::Result<u64> {
        let mut source = fs::File::open(&self.0)?;
        to.replace_with(|file| io::copy(&mut source, file))
    }

    /// Copy by streaming into a staged replacement. An oversized input preserves the destination.
    pub fn copy_to_limited(&self, to: &File, maximum: u64) -> io::Result<u64> {
        let mut source = fs::File::open(&self.0)?;
        to.replace_with(|file| {
            let copied = io::copy(&mut (&mut source).take(maximum), file)?;
            if source.read(&mut [0])? > 0 {
                return Err(file_too_large());
            }
            Ok(copied)
        })
    }

    pub fn move_to(self, to: File) -> io::Result<File> {
        fs::rename(self.0, to.path())?;
        Ok(to)
    }

    pub fn delete(&self) -> io::Result<()> {
        fs::remove_file(&self.0)
    }
}

fn file_too_large() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "file exceeds the byte limit")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenMode {
    Read,
    ReadWrite,
    Append,
}

pub struct FileHandle(fs::File);

impl FileHandle {
    pub fn size(&self) -> io::Result<u64> {
        Ok(self.0.metadata()?.len())
    }

    pub fn offset(&mut self) -> io::Result<u64> {
        self.0.stream_position()
    }

    pub fn set_offset(&mut self, offset: u64) -> io::Result<u64> {
        self.0.seek(io::SeekFrom::Start(offset))
    }

    pub fn sync(&self) -> io::Result<()> {
        self.0.sync_all()
    }
}

impl Read for FileHandle {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.0.read(bytes)
    }
}

impl Write for FileHandle {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl Seek for FileHandle {
    fn seek(&mut self, offset: io::SeekFrom) -> io::Result<u64> {
        self.0.seek(offset)
    }
}

impl Directory {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn uri(&self) -> io::Result<String> {
        file_uri(&self.0)
    }

    pub fn from_uri(uri: &str) -> io::Result<Self> {
        uri_path(uri).map(Self)
    }

    pub fn file(&self, relative: impl AsRef<Path>) -> io::Result<File> {
        Ok(File::new(self.0.join(relative_path(relative.as_ref())?)))
    }

    pub fn directory(&self, relative: impl AsRef<Path>) -> io::Result<Self> {
        Ok(Self::new(self.0.join(relative_path(relative.as_ref())?)))
    }

    pub fn exists(&self) -> bool {
        self.0.is_dir()
    }

    pub fn create(&self, options: Create) -> io::Result<()> {
        let result = if options.parents && options.exist_ok {
            return fs::create_dir_all(&self.0);
        } else {
            if options.parents {
                fs::create_dir_all(parent(&self.0)?)?;
            }
            fs::create_dir(&self.0)
        };
        match result {
            Err(error)
                if options.exist_ok
                    && error.kind() == io::ErrorKind::AlreadyExists
                    && self.exists() =>
            {
                Ok(())
            }
            result => result,
        }
    }

    pub fn list(&self) -> io::Result<Vec<Entry>> {
        fs::read_dir(&self.0)?
            .map(|entry| {
                let entry = entry?;
                let kind = entry.file_type()?;
                Ok(if kind.is_dir() {
                    Entry::Directory(Self::new(entry.path()))
                } else if kind.is_symlink() {
                    Entry::Symlink(entry.path())
                } else {
                    Entry::File(File::new(entry.path()))
                })
            })
            .collect()
    }

    pub fn move_to(self, to: Self) -> io::Result<Self> {
        fs::rename(self.0, to.path())?;
        Ok(to)
    }

    pub fn delete_empty(&self) -> io::Result<()> {
        fs::remove_dir(&self.0)
    }

    pub fn delete_tree(&self) -> io::Result<()> {
        fs::remove_dir_all(&self.0)
    }
}

/// Roots for application files, temporary entries and recoverable caches.
#[derive(Clone, Debug)]
pub struct Paths {
    pub documents: Directory,
    pub data: Directory,
    pub cache: Directory,
    pub temporary: Directory,
}

impl Paths {
    pub fn in_directory(root: &Directory) -> io::Result<Self> {
        Ok(Self {
            documents: root.directory("documents")?,
            data: root.directory("data")?,
            cache: root.directory("cache")?,
            temporary: root.directory("temp")?,
        })
    }

    /// Use desktop application roots. Mobile hosts can provide their application sandbox root.
    pub fn desktop(app_id: &str) -> io::Result<Self> {
        if app_id.is_empty()
            || !app_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid application ID",
            ));
        }
        relative_path(Path::new(app_id))?;
        let env_path = |name| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let missing = || {
            io::Error::new(
                io::ErrorKind::NotFound,
                "application directory is unavailable",
            )
        };
        let (data, cache) = if cfg!(target_os = "windows") {
            let root = env_path("LOCALAPPDATA").ok_or_else(missing)?.join(app_id);
            (root.join("Data"), root.join("Cache"))
        } else {
            let home = env_path("HOME").ok_or_else(missing)?;
            if cfg!(target_os = "macos") {
                (
                    home.join("Library/Application Support").join(app_id),
                    home.join("Library/Caches").join(app_id),
                )
            } else {
                (
                    env_path("XDG_DATA_HOME")
                        .unwrap_or_else(|| home.join(".local/share"))
                        .join(app_id),
                    env_path("XDG_CACHE_HOME")
                        .unwrap_or_else(|| home.join(".cache"))
                        .join(app_id),
                )
            }
        };
        Ok(Self {
            documents: Directory::new(data.join("documents")),
            data: Directory::new(data),
            cache: Directory::new(cache),
            temporary: Directory::new(std::env::temp_dir().join(app_id)),
        })
    }
}

/// A private staging file that is removed on drop. Close its handle before persisting on Windows.
pub struct TemporaryFile(PathBuf);

impl TemporaryFile {
    pub fn create_in(directory: &Path) -> io::Result<(Self, fs::File)> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let pid = std::process::id();
        loop {
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = directory.join(format!(".ffcrate-{pid}-{number}.tmp"));
            let mut options = fs::OpenOptions::new();
            options.read(true).write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&path) {
                Ok(file) => return Ok((Self(path), file)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn persist(mut self, destination: &Path) -> io::Result<()> {
        fs::rename(&self.0, destination)?;
        self.0.clear();
        Ok(())
    }
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.0);
        }
    }
}

fn parent(path: &Path) -> io::Result<&Path> {
    path.parent()
        .map(|parent| {
            if parent.as_os_str().is_empty() {
                Path::new(".")
            } else {
                parent
            }
        })
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))
}

fn relative_path(path: &Path) -> io::Result<&Path> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a relative child path",
        ));
    }
    Ok(path)
}

fn file_uri(path: &Path) -> io::Result<String> {
    let path = std::path::absolute(path)?;
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes()
    };
    #[cfg(not(unix))]
    let bytes = path
        .to_str()
        .ok_or_else(bad_uri)?
        .replace('\\', "/")
        .into_bytes();
    let mut uri = String::from("file://");
    if cfg!(windows) && !bytes.starts_with(b"/") {
        uri.push('/');
    }
    const HEX: &[u8] = b"0123456789ABCDEF";
    for &byte in bytes.iter() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push('%');
            uri.push(char::from(HEX[(byte >> 4) as usize]));
            uri.push(char::from(HEX[(byte & 15) as usize]));
        }
    }
    Ok(uri)
}

fn uri_path(uri: &str) -> io::Result<PathBuf> {
    let path = uri.strip_prefix("file://").ok_or_else(bad_uri)?;
    let path = path
        .strip_prefix("localhost")
        .filter(|rest| rest.starts_with('/'))
        .unwrap_or(path);
    if !path.starts_with('/') || path.contains(['?', '#']) {
        return Err(bad_uri());
    }
    let mut output = Vec::with_capacity(path.len());
    let mut input = path.bytes();
    while let Some(byte) = input.next() {
        if byte == b'%' {
            let high = input
                .next()
                .and_then(|byte| char::from(byte).to_digit(16))
                .ok_or_else(bad_uri)?;
            let low = input
                .next()
                .and_then(|byte| char::from(byte).to_digit(16))
                .ok_or_else(bad_uri)?;
            let decoded = ((high << 4) | low) as u8;
            if decoded == 0 || decoded == b'/' || (cfg!(windows) && decoded == b'\\') {
                return Err(bad_uri());
            }
            output.push(decoded);
        } else {
            if byte == 0 {
                return Err(bad_uri());
            }
            output.push(byte);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Ok(std::ffi::OsString::from_vec(output).into())
    }
    #[cfg(not(unix))]
    {
        let path = String::from_utf8(output).map_err(|_| bad_uri())?;
        let path = if cfg!(windows) && path.as_bytes().get(2) == Some(&b':') {
            &path[1..]
        } else {
            &path
        };
        Ok(PathBuf::from(path))
    }
}

fn bad_uri() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "expected a local file URI")
}
