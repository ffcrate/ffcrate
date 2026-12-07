//! Reproducible fingerprints for explicit native and portable build inputs.

use ffcrate_crypto::{Sha256, sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Digest([u8; 32]);

impl Digest {
    pub const fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(out, "{byte:02x}")?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Inputs {
    roots: Vec<PathBuf>,
    ignored: Vec<PathBuf>,
    settings: BTreeMap<String, Digest>,
}

impl Inputs {
    /// Include a file or directory relative to the project root.
    /// An empty input selection scans the root with the usual tool directories excluded.
    pub fn include(mut self, relative: impl Into<PathBuf>) -> Self {
        self.roots.push(relative.into());
        self
    }

    /// Exclude a relative path and all its descendants.
    pub fn ignore(mut self, relative: impl Into<PathBuf>) -> Self {
        self.ignored.push(relative.into());
        self
    }

    /// Hash a setting such as a toolchain ID, target, feature set or build profile.
    pub fn setting(mut self, name: impl Into<String>, value: impl AsRef<[u8]>) -> Self {
        self.settings
            .insert(name.into(), Digest(sha256(value.as_ref())));
        self
    }

    pub fn collect(&self, root: impl AsRef<Path>) -> io::Result<Manifest> {
        let root = root.as_ref().canonicalize()?;
        if !root.is_dir() {
            return Err(invalid("fingerprint root must be a directory"));
        }
        for name in self.settings.keys() {
            if name.is_empty() || name.chars().any(char::is_control) {
                return Err(invalid("a build setting must have a nonempty name"));
            }
        }
        for path in self.roots.iter().chain(&self.ignored) {
            if path.as_os_str().is_empty()
                || path
                    .components()
                    .any(|part| !matches!(part, Component::Normal(_)))
            {
                return Err(invalid(
                    "input and ignore paths must be relative to the project root",
                ));
            }
        }
        let mut files = BTreeMap::new();
        if self.roots.is_empty() {
            self.walk(&root, Path::new(""), &mut files)?;
        } else {
            for path in &self.roots {
                if self.excluded(path) {
                    continue;
                }
                for parent in path
                    .ancestors()
                    .skip(1)
                    .take_while(|path| !path.as_os_str().is_empty())
                {
                    if root
                        .join(parent)
                        .symlink_metadata()?
                        .file_type()
                        .is_symlink()
                    {
                        return Err(linked_input(parent));
                    }
                }
                self.walk(&root, path, &mut files)?;
            }
        }
        let settings = self.settings.clone();
        let mut hash = Sha256::new();
        hash.update(b"ffcrate-build-fingerprint-v1\0");
        for (kind, entries) in [(0, &files), (1, &settings)] {
            for (name, digest) in entries {
                hash.update(&[kind]);
                hash.update(&(name.len() as u64).to_le_bytes());
                hash.update(name.as_bytes());
                hash.update(digest.bytes());
            }
        }
        Ok(Manifest {
            digest: Digest(hash.finish()),
            files,
            settings,
        })
    }

    fn walk(
        &self,
        root: &Path,
        path: &Path,
        files: &mut BTreeMap<String, Digest>,
    ) -> io::Result<()> {
        if self.excluded(path) {
            return Ok(());
        }
        let absolute = root.join(path);
        let kind = absolute.symlink_metadata()?.file_type();
        if kind.is_symlink() || !absolute.canonicalize()?.starts_with(root) {
            return Err(linked_input(path));
        }
        if kind.is_dir() {
            for entry in fs::read_dir(absolute)? {
                self.walk(root, &path.join(entry?.file_name()), files)?;
            }
        } else if kind.is_file() {
            let name = path
                .to_str()
                .ok_or_else(|| invalid("build input path must be UTF-8"))?
                .replace(std::path::MAIN_SEPARATOR, "/");
            if name.chars().any(char::is_control) {
                return Err(invalid("build input path contains a control character"));
            }
            if let std::collections::btree_map::Entry::Vacant(slot) = files.entry(name) {
                slot.insert(hash_file(&absolute)?);
            }
        } else {
            return Err(invalid(format!(
                "unsupported build input: {}",
                path.display()
            )));
        }
        Ok(())
    }

    fn excluded(&self, path: &Path) -> bool {
        self.ignored
            .iter()
            .any(|excluded| path.starts_with(excluded))
            || default_excluded(path)
    }
}

fn linked_input(path: &Path) -> io::Error {
    invalid(format!(
        "fingerprint input follows a link: {}",
        path.display()
    ))
}

fn default_excluded(path: &Path) -> bool {
    path.components().any(|part| {
        let name = part.as_os_str().to_str().unwrap_or_default();
        matches!(
            name,
            ".git"
                | "target"
                | ".agents"
                | ".codex"
                | ".DS_Store"
                | "node_modules"
                | "__pycache__"
                | ".env"
        ) || name.starts_with(".env.")
    })
}

fn hash_file(path: &Path) -> io::Result<Digest> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 32 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(Digest(hash.finish()))
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Manifest {
    pub digest: Digest,
    files: BTreeMap<String, Digest>,
    settings: BTreeMap<String, Digest>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    Added,
    Removed,
    Modified,
}

impl Manifest {
    pub fn files(&self) -> &BTreeMap<String, Digest> {
        &self.files
    }
    pub fn settings(&self) -> &BTreeMap<String, Digest> {
        &self.settings
    }

    pub fn file_changes<'a>(&'a self, newer: &'a Self) -> Vec<(&'a str, Change)> {
        changes(&self.files, &newer.files)
    }

    pub fn setting_changes<'a>(&'a self, newer: &'a Self) -> Vec<(&'a str, Change)> {
        changes(&self.settings, &newer.settings)
    }
}

fn changes<'a>(
    before: &'a BTreeMap<String, Digest>,
    after: &'a BTreeMap<String, Digest>,
) -> Vec<(&'a str, Change)> {
    let names = before.keys().chain(after.keys()).collect::<BTreeSet<_>>();
    names
        .into_iter()
        .filter_map(|name| match (before.get(name), after.get(name)) {
            (None, Some(_)) => Some((name.as_str(), Change::Added)),
            (Some(_), None) => Some((name.as_str(), Change::Removed)),
            (Some(old), Some(new)) if old != new => Some((name.as_str(), Change::Modified)),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_and_build_settings_matter_with_stable_relative_paths() {
        let key = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("ffcrate-fingerprint-{key}-{}", std::process::id()));
        fs::create_dir_all(root.join("target")).unwrap();
        fs::write(root.join("source.rs"), b"fn main() {}").unwrap();
        fs::write(root.join("target/cache"), b"ignored").unwrap();
        let before = Inputs::default()
            .setting("profile", "release")
            .collect(&root)
            .unwrap();
        let selected = Inputs::default()
            .include("source.rs")
            .setting("profile", "release")
            .collect(&root)
            .unwrap();
        assert_eq!(before, selected);
        fs::rename(root.join("source.rs"), root.join("main.rs")).unwrap();
        let after = Inputs::default()
            .setting("profile", "debug")
            .collect(&root)
            .unwrap();
        fs::remove_dir_all(&root).unwrap();
        assert_ne!(before.digest, after.digest);
        assert_eq!(
            before.file_changes(&after),
            [("main.rs", Change::Added), ("source.rs", Change::Removed)]
        );
        assert_eq!(
            before.setting_changes(&after),
            [("profile", Change::Modified)]
        );
    }

    #[cfg(unix)]
    #[test]
    fn explicitly_included_files_cannot_follow_a_parent_symlink() {
        let tag = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("ffcrate-fingerprint-link-{tag}"));
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(root.join("data/manifest"), "sample").unwrap();
        std::os::unix::fs::symlink("data", root.join("alias")).unwrap();
        let result = Inputs::default().include("alias/manifest").collect(&root);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidInput);
    }
}
