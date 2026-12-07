use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io,
    path::{Component, Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, SystemTime},
};

pub(super) const STATE: &str = "/__ffcrate_dev/state";
pub(super) const SCRIPT: &str = "/__ffcrate_dev/reload.js";
pub(super) const RELOAD: &[u8] = include_bytes!("../assets/development.js");

#[derive(Default)]
struct Builds {
    current: Option<Arc<Publication>>,
    previous: Option<Arc<Publication>>,
    status: BuildStatus,
}

#[derive(Clone, Copy, Default)]
enum BuildStatus {
    #[default]
    Building,
    Ready,
    Failed,
}

impl BuildStatus {
    fn label(self) -> &'static str {
        match self {
            Self::Building => "Building Storybook…",
            Self::Ready => "",
            Self::Failed => "Storybook build failed. See the development server terminal.",
        }
    }
}

pub(super) struct Development {
    builds: Mutex<Builds>,
}

impl Development {
    pub(super) fn start(root: PathBuf) -> io::Result<Arc<Self>> {
        if !root.join("scripts/build-web-storybook.sh").is_file() {
            return Err(io::Error::other("Run dev from the FFCrate repository root"));
        }
        let output = root.join("target/storybook-web-dev");
        fs::create_dir_all(&output)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(output.join("server.lock"))?;
        lock.try_lock().map_err(|error| {
            let error = io::Error::from(error);
            if error.kind() == io::ErrorKind::WouldBlock {
                io::Error::new(
                    error.kind(),
                    "This worktree already has a web development server",
                )
            } else {
                error
            }
        })?;
        let session = output.join("published");
        match fs::remove_dir_all(&session) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        fs::create_dir(&session)?;
        let development = Arc::new(Self {
            builds: Mutex::new(Builds::default()),
        });
        let worker = development.clone();
        thread::spawn(move || {
            let _lock = lock;
            worker.watch(root, output.join("exporter"), session);
        });
        Ok(development)
    }

    pub(super) fn state(&self) -> String {
        let builds = self.builds.lock().unwrap();
        let version = builds.current.as_ref().map_or("", |site| &site.version);
        format!("{version}\n{}", builds.status.label())
    }

    pub(super) fn publication(&self, path: &str) -> Option<Arc<Publication>> {
        let builds = self.builds.lock().unwrap();
        if let Some(previous) = &builds.previous
            && path
                .strip_prefix("/assets/")
                .and_then(|asset| asset.split_once('/'))
                .is_some_and(|(version, _)| version == previous.version)
        {
            return Some(previous.clone());
        }
        builds.current.clone()
    }

    fn watch(&self, root: PathBuf, exporter: PathBuf, session: PathBuf) {
        let mut previous = None;
        let mut revision = 0_u64;
        loop {
            let source = source_snapshot(&root);
            if previous.as_ref() == Some(&source) {
                thread::sleep(Duration::from_millis(350));
                continue;
            }
            self.builds.lock().unwrap().status = BuildStatus::Building;
            revision += 1;
            let mut site = Publication {
                directory: session.join(revision.to_string()),
                version: String::new(),
            };
            let result = site.build(&root, &exporter);
            if source != source_snapshot(&root) {
                continue;
            }
            previous = Some(source);
            let mut builds = self.builds.lock().unwrap();
            match result {
                Ok(()) => {
                    let old = builds.current.replace(Arc::new(site));
                    let retired = std::mem::replace(&mut builds.previous, old);
                    builds.status = BuildStatus::Ready;
                    drop(builds);
                    drop(retired);
                }
                Err(error) => {
                    eprintln!("FFCrate Web Storybook: {error}");
                    builds.status = BuildStatus::Failed;
                }
            }
        }
    }
}

pub(super) struct Publication {
    pub(super) directory: PathBuf,
    version: String,
}

impl Publication {
    fn build(&mut self, root: &Path, exporter: &Path) -> io::Result<()> {
        let status = Command::new("sh")
            .arg("./scripts/build-web-storybook.sh")
            .arg(&self.directory)
            .current_dir(root)
            .env("FFCRATE_WEB_PROFILE", "web-dev")
            .env("FFCRATE_WEB_EXPORT_PROFILE", "dev")
            .env("CARGO_TARGET_DIR", exporter)
            .status()?;
        if !status.success() {
            return Err(io::Error::other(format!("build exited with {status}")));
        }
        (_, self.version) = super::read_build(&self.directory)?;
        Ok(())
    }

    pub(super) fn page(&self, path: &str, query: &str) -> io::Result<Option<String>> {
        let route = Path::new(path.trim_matches('/'));
        if route
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
        {
            return Ok(None);
        }
        let is_embed = path.starts_with("/embed/");
        let prerendered = self.directory.join(route).join("index.html");
        let file = if path == "/spa.html"
            || (!is_embed
                && prerendered.is_file()
                && query.split('&').any(|parameter| parameter == "render=spa"))
        {
            self.directory.join("spa.html")
        } else {
            prerendered
        };
        if !file.is_file() {
            return Ok(None);
        }
        fs::read_to_string(file).map(|page| Some(with_reload(page, &self.version)))
    }
}

impl Drop for Publication {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

pub(super) fn waiting_page() -> String {
    with_reload(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>FFCrate Web Storybook</title></head><body><h1>FFCrate Web Storybook</h1><p role=\"status\" id=\"ff-dev-status\">Building Storybook…</p></body></html>".into(),
        "",
    )
}

fn with_reload(mut page: String, version: &str) -> String {
    if let Some(end) = page.find("</head>") {
        page.insert_str(
            end,
            &format!(
                r#"<script defer id="ff-dev-reload" src="{SCRIPT}" data-version="{version}"></script>"#
            ),
        );
    }
    page
}

fn source_snapshot(root: &Path) -> BTreeMap<PathBuf, (u64, Option<SystemTime>)> {
    let mut files = BTreeMap::new();
    for path in [
        "Cargo.toml",
        "Cargo.lock",
        ".cargo/config.toml",
        "assets/brand",
        "apps/storybook",
        "crates",
        "db",
        "files",
        "phone",
        "tools/icon-font",
        "tools/preview",
        "scripts/build-wasm.sh",
        "scripts/build-web-storybook.sh",
    ] {
        snapshot(&root.join(path), &mut files);
    }
    files
}

fn snapshot(path: &Path, files: &mut BTreeMap<PathBuf, (u64, Option<SystemTime>)>) {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return;
    };
    if metadata.is_file() {
        files.insert(path.to_owned(), (metadata.len(), metadata.modified().ok()));
    } else if metadata.is_dir()
        && let Ok(children) = fs::read_dir(path)
    {
        for child in children.flatten() {
            snapshot(&child.path(), files);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_new_routes_and_versioned_assets_from_their_export() {
        let directory = std::env::temp_dir().join(format!(
            "ffcrate-web-development-test-{}",
            std::process::id()
        ));
        let current = Arc::new(Publication {
            directory: directory.join("new"),
            version: "new".into(),
        });
        let previous = Arc::new(Publication {
            directory: directory.join("old"),
            version: "old".into(),
        });
        fs::create_dir_all(current.directory.join("new-story")).unwrap();
        fs::write(
            current.directory.join("new-story/index.html"),
            "<html><head></head><body>New story</body></html>",
        )
        .unwrap();
        fs::write(current.directory.join("app.wasm"), b"\0asm").unwrap();
        let development = Development {
            builds: Mutex::new(Builds {
                current: Some(current.clone()),
                previous: Some(previous.clone()),
                status: BuildStatus::Ready,
            }),
        };
        let page = current.page("/new-story/", "").unwrap().unwrap();
        assert!(page.contains("New story"));
        assert!(page.contains(r#"data-version="new""#));
        assert!(current.page("/app.wasm", "").unwrap().is_none());
        assert!(current.page("/../new-story/", "").unwrap().is_none());
        assert!(Arc::ptr_eq(
            &development.publication("/assets/old/app.wasm").unwrap(),
            &previous,
        ));
        assert!(Arc::ptr_eq(
            &development.publication("/new-story/").unwrap(),
            &current,
        ));
        drop(development);
        drop(current);
        drop(previous);
        fs::remove_dir(directory).unwrap();
    }
}
