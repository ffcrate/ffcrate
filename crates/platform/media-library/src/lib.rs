//! A media catalogue over app-owned directories and Apple Photos.
use ffcrate_files::{Create, Directory, Entry, File};
use std::{
    collections::BTreeSet,
    io,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[cfg(target_os = "android")]
pub mod android;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod photos;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Image,
    Video,
}

impl Kind {
    pub fn of(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "jpg" | "jpeg" | "png" | "gif" | "heic" | "heif" | "webp" | "avif" | "tiff" | "tif"
            | "bmp" | "dng" => Some(Self::Image),
            "mov" | "mp4" | "m4v" | "webm" | "avi" | "mkv" | "3gp" => Some(Self::Video),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Query {
    pub kind: Option<Kind>,
    pub offset: usize,
    pub limit: usize,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            kind: None,
            offset: 0,
            limit: 50,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page<T> {
    pub entries: Vec<T>,
    pub next_offset: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub id: PathBuf,
    pub file: File,
    pub kind: Kind,
    pub bytes: u64,
    pub modified: Option<SystemTime>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Album {
    pub id: PathBuf,
    pub items: usize,
    pub bytes: u64,
}

pub struct Library {
    root: Directory,
}

impl Library {
    pub fn open(root: Directory) -> io::Result<Self> {
        root.create(Create {
            parents: true,
            exist_ok: true,
        })?;
        let root = Directory::new(root.path().canonicalize()?);
        Ok(Self { root })
    }

    pub fn root(&self) -> &Directory {
        &self.root
    }

    pub fn create_album(&self, name: impl AsRef<Path>) -> io::Result<Directory> {
        let name = name.as_ref();
        if name.components().count() != 1 {
            return Err(invalid("album name must be a single directory name"));
        }
        let directory = self.root.directory(name)?;
        directory.create(Create::default())?;
        Ok(directory)
    }

    /// Copy a picked or application-owned file into an album. Existing files are replaced atomically.
    pub fn import(&self, source: &File, album: Option<&Path>) -> io::Result<Asset> {
        let directory = self.album(album)?;
        let name = source
            .name()
            .ok_or_else(|| invalid("source has no filename"))?;
        let kind = Kind::of(source.path()).ok_or_else(|| invalid("unsupported media extension"))?;
        let file = directory.file(name)?;
        source.copy_to(&file)?;
        self.asset(file, kind)
    }

    pub fn remove(&self, id: &Path) -> io::Result<()> {
        let file = self.root.file(id)?;
        if Kind::of(file.path()).is_none()
            || !file.path().canonicalize()?.starts_with(self.root.path())
        {
            return Err(invalid("asset is outside the media library"));
        }
        file.delete()
    }

    pub fn list(&self, album: Option<&Path>, query: Query) -> io::Result<Page<Asset>> {
        let directory = self.album(album)?;
        let mut entries = self.scan(&directory, query.kind)?;
        entries.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.id.cmp(&b.id)));
        let limit = query.limit.clamp(1, 500);
        let next = query.offset.saturating_add(limit);
        let next_offset = (next < entries.len()).then_some(next);
        let entries = entries.into_iter().skip(query.offset).take(limit).collect();
        Ok(Page {
            entries,
            next_offset,
        })
    }

    pub fn albums(&self) -> io::Result<Vec<Album>> {
        let mut albums = Vec::new();
        for entry in self.root.list()? {
            let Entry::Directory(directory) = entry else {
                continue;
            };
            let entries = self.scan(&directory, None)?;
            albums.push(Album {
                id: self.relative(directory.path())?,
                items: entries.len(),
                bytes: entries.iter().map(|item| item.bytes).sum(),
            });
        }
        albums.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(albums)
    }

    fn album(&self, album: Option<&Path>) -> io::Result<Directory> {
        let Some(album) = album else {
            return Ok(self.root.clone());
        };
        let path = self.root.directory(album)?.path().canonicalize()?;
        if !path.starts_with(self.root.path()) || path == self.root.path() {
            return Err(invalid("album is outside the media library"));
        }
        Ok(Directory::new(path))
    }

    fn scan(&self, directory: &Directory, kind: Option<Kind>) -> io::Result<Vec<Asset>> {
        let mut assets = Vec::new();
        let mut folders = vec![directory.clone()];
        let mut visited = BTreeSet::new();
        while let Some(directory) = folders.pop() {
            let canonical = directory.path().canonicalize()?;
            if !canonical.starts_with(self.root.path()) || !visited.insert(canonical) {
                continue;
            }
            for entry in directory.list()? {
                match entry {
                    Entry::Directory(directory) => folders.push(directory),
                    Entry::File(file) => {
                        if let Some(actual) = Kind::of(file.path())
                            && kind.is_none_or(|kind| actual == kind)
                        {
                            assets.push(self.asset(file, actual)?);
                        }
                    }
                    Entry::Symlink(_) => {}
                }
            }
        }
        Ok(assets)
    }

    fn asset(&self, file: File, kind: Kind) -> io::Result<Asset> {
        let info = file.info()?;
        Ok(Asset {
            id: self.relative(file.path())?,
            file,
            kind,
            bytes: info.bytes,
            modified: info.modified,
        })
    }

    fn relative(&self, path: &Path) -> io::Result<PathBuf> {
        path.strip_prefix(self.root.path())
            .map(Path::to_owned)
            .map_err(|_| invalid("path is outside the media library"))
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
