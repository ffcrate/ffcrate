//! Resolve typed bundled and local resources or download HTTPS assets using the system transport.
use ffcrate_files::{Directory, File, TemporaryFile};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

#[cfg(feature = "cache")]
pub mod images;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Asset {
    Bundled {
        name: &'static str,
        bytes: &'static [u8],
    },
    Local(File),
    Remote(String),
}

impl Asset {
    pub const fn bundled(name: &'static str, bytes: &'static [u8]) -> Self {
        Self::Bundled { name, bytes }
    }

    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self::Local(File::new(path))
    }

    pub fn remote(url: impl Into<String>) -> io::Result<Self> {
        let url = url.into();
        if !url.starts_with("https://") {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "asset URL must use HTTPS",
            ));
        }
        Ok(Self::Remote(url))
    }

    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Bundled { name, .. } => Path::new(name).file_name()?.to_str(),
            Self::Local(file) => file.name()?.to_str(),
            Self::Remote(url) => {
                let address = url.split(['?', '#']).next()?;
                let rest = address.strip_prefix("https://")?;
                rest.split_once('/')?
                    .1
                    .rsplit('/')
                    .next()
                    .filter(|name| !name.is_empty())
            }
        }
    }

    /// Put this asset at a local path, with a maximum input size and an atomic replacement.
    /// Call on a worker when the source is remote.
    pub fn materialize(&self, destination: &File, limit: u64) -> io::Result<()> {
        match self {
            Self::Bundled { bytes, .. } if bytes.len() as u64 <= limit => destination.write(bytes),
            Self::Bundled { .. } => Err(too_large()),
            Self::Local(source) => {
                let mut source = fs::File::open(source.path())?.take(limit.saturating_add(1));
                destination.replace_with(|output| {
                    let copied = io::copy(&mut source, output)?;
                    if copied > limit {
                        Err(too_large())
                    } else {
                        Ok(())
                    }
                })
            }
            Self::Remote(url) => {
                let directory = destination.parent().ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "asset needs a parent directory",
                    )
                })?;
                let pending = stage_download(url, directory.path(), limit)?;
                fs::OpenOptions::new()
                    .write(true)
                    .open(pending.path())?
                    .sync_all()?;
                pending.persist(destination.path())
            }
        }
    }

    pub fn install(&self, directory: &Directory, limit: u64) -> io::Result<File> {
        let name = self
            .name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "asset has no filename"))?;
        let file = directory.file(name)?;
        self.materialize(&file, limit)?;
        Ok(file)
    }
}

#[macro_export]
macro_rules! asset {
    ($path:literal) => {
        $crate::Asset::bundled($path, include_bytes!($path))
    };
}

fn stage_download(url: &str, directory: &Path, limit: u64) -> io::Result<TemporaryFile> {
    let directory = if directory.as_os_str().is_empty() {
        Path::new(".")
    } else {
        directory
    };
    let (pending, file) = TemporaryFile::create_in(directory)?;
    drop(file);
    ffcrate_http::download(url, pending.path(), limit, false).map_err(io::Error::other)?;
    Ok(pending)
}

fn too_large() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "asset exceeds the byte limit")
}
