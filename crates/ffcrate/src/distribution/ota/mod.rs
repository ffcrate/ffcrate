//! Signed release feeds and complete application package updates.

use std::{
    collections::BTreeMap,
    fmt,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    str::FromStr,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod index;
mod platform;
use index::Release;

const INDEX_LIMIT: u64 = 64 * 1024;
const PACKAGE_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

/// Four numeric components so comparisons also match MSIX package versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u16, pub u16, pub u16, pub u16);

impl FromStr for Version {
    type Err = String;
    fn from_str(value: &str) -> Result<Self, String> {
        let mut parts = [0; 4];
        let mut count = 0;
        for (offset, part) in value.split('.').enumerate() {
            if offset >= parts.len() || part.is_empty() || !part.bytes().all(|c| c.is_ascii_digit())
            {
                return Err("invalid version".into());
            }
            parts[offset] = part.parse().map_err(|_| "invalid version component")?;
            count += 1;
        }
        if count < 3 {
            return Err("expected a version such as 1.2.3.0".into());
        }
        Ok(Self(parts[0], parts[1], parts[2], parts[3]))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}.{}", self.0, self.1, self.2, self.3)
    }
}

#[derive(Clone)]
pub struct Config {
    application: String,
    channel: String,
    installed: Version,
    sources: Vec<String>,
    keys: Vec<Vec<u8>>,
}

impl Config {
    pub fn new(
        application: impl Into<String>,
        channel: impl Into<String>,
        installed: Version,
    ) -> Self {
        Self {
            application: application.into(),
            channel: channel.into(),
            installed,
            sources: Vec::new(),
            keys: Vec::new(),
        }
    }

    /// A direct URL to the signed index. GitHub Pages and release assets work with the same index format.
    pub fn source(mut self, url: impl Into<String>) -> Self {
        let url = url.into();
        if !self.sources.contains(&url) {
            self.sources.push(url);
        }
        self
    }

    /// Pin an RSA modulus in hexadecimal. The signing key uses public exponent 65537.
    /// Pin two keys during a rotation so either can authenticate an index.
    pub fn public_key(mut self, modulus_hex: &str) -> Result<Self, String> {
        let modulus = index::hex(modulus_hex).ok_or("invalid hexadecimal public key")?;
        if !matches!(modulus.len(), 256 | 384 | 512)
            || modulus[0] < 128
            || modulus[modulus.len() - 1] & 1 == 0
        {
            return Err("expected a 2048, 3072 or 4096 bit RSA modulus".into());
        }
        self.keys.push(modulus);
        Ok(self)
    }
}

/// Override transport for an application-owned cache, an intranet proxy, or a test fixture.
/// The updater still verifies every index and package. The destination is an existing private file.
pub trait Transport: Send + Sync {
    fn download(&self, url: &str, destination: &Path, max_bytes: u64) -> Result<(), String>;
}

struct Https;
impl Transport for Https {
    fn download(&self, url: &str, destination: &Path, max_bytes: u64) -> Result<(), String> {
        platform::download(url, destination, max_bytes, max_bytes <= INDEX_LIMIT)
    }
}

pub struct Updater {
    config: Config,
    transport: Arc<dyn Transport>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceStatus {
    pub url: String,
    pub result: Result<Version, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceProgress {
    /// Index in the configured source list.
    pub index: usize,
    pub version: Option<Version>,
    pub elapsed: Duration,
}

pub struct Check {
    pub sources: Vec<SourceStatus>,
    pub offer: Option<Offer>,
}

impl Updater {
    pub fn new(config: Config) -> Result<Self, String> {
        if config.sources.is_empty() || config.sources.len() > 16 || config.keys.is_empty() {
            return Err("OTA requires up to 16 HTTPS sources and at least one public key".into());
        }
        if !index::name(&config.application) || !index::name(&config.channel) {
            return Err("invalid application or channel identifier".into());
        }
        if config.sources.iter().any(|url| !index::https(url)) {
            return Err("OTA sources must be HTTPS URLs".into());
        }
        Ok(Self {
            config,
            transport: Arc::new(Https),
        })
    }

    pub fn transport(mut self, transport: impl Transport + 'static) -> Self {
        self.transport = Arc::new(transport);
        self
    }

    /// Checks all mirrors concurrently. Run from a worker thread.
    pub fn check(&self) -> Result<Check, String> {
        self.check_with_progress(|_| {})
    }

    /// Report each finished mirror check in completion order before selecting a release.
    pub fn check_with_progress(
        &self,
        mut report: impl FnMut(SourceProgress),
    ) -> Result<Check, String> {
        use std::{
            panic::{AssertUnwindSafe, catch_unwind},
            sync::mpsc,
        };
        let target = platform::target().ok_or("no update target on this platform")?;
        let at = unix_time()?;
        let checked = thread::scope(|scope| {
            let (send, receive) = mpsc::channel();
            for (index, source) in self.config.sources.iter().enumerate() {
                let send = send.clone();
                scope.spawn(move || {
                    let start = Instant::now();
                    let result =
                        catch_unwind(AssertUnwindSafe(|| self.read_source(source, target, at)))
                            .unwrap_or_else(|_| Err("transport panicked".into()));
                    let _ = send.send((index, start.elapsed(), result));
                });
            }
            drop(send);
            let mut checked = vec![None; self.config.sources.len()];
            for (index, elapsed, result) in receive {
                report(SourceProgress {
                    index,
                    version: result.as_ref().ok().map(|release| release.version),
                    elapsed,
                });
                checked[index] = Some(result);
            }
            checked
                .into_iter()
                .map(|result| result.unwrap_or_else(|| Err("source check did not finish".into())))
                .collect::<Vec<_>>()
        });
        let mut releases: BTreeMap<Version, Vec<Release>> = BTreeMap::new();
        let mut sources = Vec::new();
        for (url, result) in self.config.sources.iter().cloned().zip(checked) {
            let status = result
                .as_ref()
                .map(|release| release.version)
                .map_err(String::clone);
            sources.push(SourceStatus {
                url,
                result: status,
            });
            if let Ok(release) = result
                && release.version > self.config.installed
            {
                let matches = releases.entry(release.version).or_default();
                if let Some(first) = matches.first()
                    && (first.length != release.length || first.digest != release.digest)
                {
                    return Err(format!(
                        "trusted feeds disagree on package for {}",
                        release.version
                    ));
                }
                matches.push(release);
            }
        }
        let candidates: Vec<_> = releases.into_values().rev().flatten().collect();
        let offer = (!candidates.is_empty()).then(|| Offer {
            candidates,
            transport: self.transport.clone(),
        });
        Ok(Check { sources, offer })
    }

    fn read_source(&self, source: &str, target: &str, at: u64) -> Result<Release, String> {
        let staging = Staging::new("index")?;
        self.transport
            .download(source, &staging.file, INDEX_LIMIT)?;
        let bytes = index::read(&staging.file, INDEX_LIMIT)?;
        authenticated_release(&self.config, &bytes, target, at)
    }
}

fn authenticated_release(
    config: &Config,
    bytes: &[u8],
    target: &str,
    now: u64,
) -> Result<Release, String> {
    if bytes.len() as u64 > INDEX_LIMIT {
        return Err("index exceeds the size limit".into());
    }
    let (signature, body) = index::envelope(bytes)?;
    if !config
        .keys
        .iter()
        .any(|key| platform::verify(key, body, &signature))
    {
        return Err("invalid index signature".into());
    }
    index::release(body, config, target, now)
}

/// Checks the immutable descriptor bundled with an offline installer and stages the package locally.
/// The online index expiry is a feed freshness policy. Offline copies still check the signature,
/// application, channel, target, version, package size and package digest.
pub fn stage_offline(
    config: &Config,
    descriptor: &[u8],
    package: impl io::Read,
) -> Result<StagedUpdate, String> {
    stage_offline_with_progress(config, descriptor, package, |_| {})
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageProgress {
    Transfer { bytes: u64, total: u64 },
    Verify,
}

/// Stages a bundled package, reporting bytes copied and the final integrity check.
pub fn stage_offline_with_progress(
    config: &Config,
    descriptor: &[u8],
    package: impl io::Read,
    mut report: impl FnMut(PackageProgress),
) -> Result<StagedUpdate, String> {
    let target = platform::target().ok_or("no desktop update target on this platform")?;
    let release = authenticated_release(config, descriptor, target, 0)?;
    if release.version <= config.installed {
        return Err("package is not newer than the installed version".into());
    }
    let staging = Staging::new(platform::extension()?)?;
    {
        let out = fs::OpenOptions::new()
            .write(true)
            .open(&staging.file)
            .map_err(io_error)?;
        let mut out = TransferWriter {
            file: out,
            bytes: 0,
            total: release.length,
            report: &mut report,
        };
        (out.report)(PackageProgress::Transfer {
            bytes: 0,
            total: out.total,
        });
        io::copy(&mut package.take(release.length + 1), &mut out).map_err(io_error)?;
    }
    report(PackageProgress::Verify);
    verify_package(&staging.file, &release)?;
    Ok(StagedUpdate {
        release,
        staging,
        online: false,
    })
}

struct TransferWriter<'a> {
    file: File,
    bytes: u64,
    total: u64,
    report: &'a mut dyn FnMut(PackageProgress),
}

impl io::Write for TransferWriter<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let written = self.file.write(data)?;
        let previous = self.bytes;
        self.bytes += written as u64;
        if previous.saturating_mul(100) / self.total != self.bytes.saturating_mul(100) / self.total
        {
            (self.report)(PackageProgress::Transfer {
                bytes: self.bytes.min(self.total),
                total: self.total,
            });
        }
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

pub struct Offer {
    candidates: Vec<Release>,
    transport: Arc<dyn Transport>,
}

impl Offer {
    pub fn version(&self) -> Version {
        self.candidates[0].version
    }

    /// The App Store listing authenticated by the signed release feed.
    #[cfg(target_os = "ios")]
    pub fn app_store_url(&self) -> Result<&str, String> {
        let url = self
            .candidates
            .first()
            .ok_or("no update candidate")?
            .url
            .as_str();
        if url.starts_with("https://apps.apple.com/") && url.contains("/app/") {
            Ok(url)
        } else {
            Err("the iOS release must link to its App Store listing".into())
        }
    }

    /// Downloads the newest reachable candidate whose size and digest match the signed index.
    pub fn stage(&self) -> Result<StagedUpdate, String> {
        self.stage_package(None)
    }

    /// Like `stage`, with progress in actual bytes written for each candidate download.
    pub fn stage_with_progress(
        &self,
        mut report: impl FnMut(PackageProgress),
    ) -> Result<StagedUpdate, String> {
        self.stage_package(Some(&mut report))
    }

    fn stage_package(
        &self,
        mut report: Option<&mut dyn FnMut(PackageProgress)>,
    ) -> Result<StagedUpdate, String> {
        let extension = platform::extension()?;
        let now = unix_time()?;
        let mut errors = Vec::new();
        for release in &self.candidates {
            if release.expires <= now {
                errors.push(format!("{} index expired", release.version));
                continue;
            }
            let staging = Staging::new(extension)?;
            let result = match report.as_deref_mut() {
                Some(report) => self.download_with_progress(release, &staging.file, report),
                None => self
                    .transport
                    .download(&release.url, &staging.file, release.length),
            };
            match result.and_then(|()| {
                if let Some(report) = report.as_deref_mut() {
                    report(PackageProgress::Verify);
                }
                verify_package(&staging.file, release)
            }) {
                Ok(()) => {
                    return Ok(StagedUpdate {
                        release: release.clone(),
                        staging,
                        online: true,
                    });
                }
                Err(error) => errors.push(format!("{}: {error}", release.version)),
            }
        }
        Err(errors.join(" · "))
    }

    fn download_with_progress(
        &self,
        release: &Release,
        path: &Path,
        report: &mut dyn FnMut(PackageProgress),
    ) -> Result<(), String> {
        use std::{sync::mpsc, time::Duration};
        let total = release.length;
        let mut bytes = 0;
        report(PackageProgress::Transfer { bytes, total });
        thread::scope(|scope| {
            let (sender, finished) = mpsc::sync_channel(1);
            let worker = scope.spawn(move || {
                let _ = sender.send(self.transport.download(&release.url, path, total));
            });
            let result = loop {
                match finished.recv_timeout(Duration::from_millis(80)) {
                    Ok(result) => break result,
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        break Err("package download worker failed".into());
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let written = fs::metadata(path).map_or(0, |file| file.len().min(total));
                        if written > bytes {
                            bytes = written;
                            report(PackageProgress::Transfer { bytes, total });
                        }
                    }
                }
            };
            let _ = worker.join();
            if result.is_ok() {
                let bytes = fs::metadata(path).map_or(0, |file| file.len().min(total));
                report(PackageProgress::Transfer { bytes, total });
            }
            result
        })
    }
}

pub struct StagedUpdate {
    release: Release,
    staging: Staging,
    online: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallProgress {
    Verify,
    Apply,
}

/// A registered package store offered by Windows for signed MSIX deployment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallVolume {
    pub path: String,
    pub is_default: bool,
}

/// List mounted Windows package stores. Call from a worker.
#[cfg(target_os = "windows")]
pub fn install_volumes() -> Result<Vec<InstallVolume>, String> {
    platform::install_volumes()
}

impl StagedUpdate {
    pub fn version(&self) -> Version {
        self.release.version
    }

    /// Revalidates and applies a complete package. A Windows app may defer its own registration
    /// until it exits. Call from a worker in response to an installation request.
    pub fn install(&self) -> Result<(), String> {
        self.apply(true, None, |_| {})
    }

    /// Applies the package and waits for the operating system to finish installation.
    /// For a standalone setup app, where deferred registration would give a premature result.
    pub fn install_now(&self, report: impl FnMut(InstallProgress)) -> Result<(), String> {
        self.apply(false, None, report)
    }

    /// Install into a mounted package store without changing the system's default store.
    #[cfg(target_os = "windows")]
    pub fn install_on_volume(
        &self,
        volume: &InstallVolume,
        report: impl FnMut(InstallProgress),
    ) -> Result<(), String> {
        self.apply(false, Some(&volume.path), report)
    }

    fn apply(
        &self,
        defer: bool,
        volume: Option<&str>,
        mut report: impl FnMut(InstallProgress),
    ) -> Result<(), String> {
        report(InstallProgress::Verify);
        if self.online && self.release.expires <= unix_time()? {
            return Err("update index expired; check again".into());
        }
        verify_package(&self.staging.file, &self.release)?;
        #[cfg(target_os = "macos")]
        platform::check_installer(&self.staging.file)?;
        report(InstallProgress::Apply);
        platform::install(&self.staging.file, &self.release, defer, volume)
    }
}

fn verify_package(path: &Path, release: &Release) -> Result<(), String> {
    let input = File::open(path).map_err(io_error)?;
    if input.metadata().map_err(io_error)?.len() != release.length {
        return Err("package size differs from signed index".into());
    }
    if platform::sha256(input)? != release.digest {
        return Err("package SHA-256 differs from signed index".into());
    }
    Ok(())
}

struct Staging {
    directory: PathBuf,
    file: PathBuf,
}

impl Staging {
    fn new(extension: &str) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        #[cfg(target_os = "android")]
        let temp = crate::desktop::mobile_cache_dir();
        #[cfg(not(target_os = "android"))]
        let temp = std::env::temp_dir();
        let directory = temp.join(format!("ffcrate-ota-{}-{stamp}-{id}", std::process::id()));
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        builder.create(&directory).map_err(io_error)?;
        let entry = Self {
            file: directory.join(format!("update.{extension}")),
            directory,
        };
        File::create_new(&entry.file).map_err(io_error)?;
        Ok(entry)
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.file);
        let _ = fs::remove_dir(&self.directory);
    }
}

fn unix_time() -> Result<u64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|e| e.to_string())
}

fn io_error(error: io::Error) -> String {
    error.to_string()
}
