use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use crate::{OTA_AUTO_CHECK, OTA_CHECK, OTA_INSTALL, OTA_STAGE};
use ffcrate::{
    desktop::{Application, Worker},
    ota::{Config, Offer, StagedUpdate, Transport, Updater, Version},
};

const APP: &str = "local.factory.ffcrate.storybook";
#[cfg(not(any(target_os = "ios", target_os = "android")))]
const FIRST: &str = "https://github.storybook.invalid/releases/latest/download/update.ffcrate";
const SECOND: &str = "https://pages.storybook.invalid/ota/update.ffcrate";
const OFFLINE: &str = "https://mirror.storybook.invalid/update.ffcrate";
#[cfg(not(any(target_os = "ios", target_os = "android")))]
const OLDER: &[u8] = include_bytes!("../../../../../assets/test/ota/older.ffcrate");
#[cfg(not(any(target_os = "ios", target_os = "android")))]
const LATEST: &[u8] = include_bytes!("../../../../../assets/test/ota/latest.ffcrate");
#[cfg(not(any(target_os = "ios", target_os = "android")))]
const PAYLOAD: &[u8] = include_bytes!("../../../../../assets/test/ota/payload.txt");
#[cfg(not(any(target_os = "ios", target_os = "android")))]
const KEY: &str = include_str!("../../../../../assets/test/ota/public.hex");
#[cfg(any(target_os = "ios", target_os = "android"))]
const LATEST: &[u8] = include_bytes!("../../../mobile/fixture/update.ffcrate");
#[cfg(any(target_os = "ios", target_os = "android"))]
const PAYLOAD: &[u8] = include_bytes!("../../../mobile/fixture/payload.txt");
#[cfg(any(target_os = "ios", target_os = "android"))]
const KEY: &str = include_str!("../../../mobile/fixture/public.hex");

pub fn is_demo() -> bool {
    option_env!("FFCRATE_OTA_SOURCES").is_none()
}

pub fn installed() -> &'static str {
    option_env!("FFCRATE_OTA_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

pub fn configure<S: ffcrate::Scene + 'static>(app: Application<S>) -> Application<S> {
    let pipeline = Arc::new(Mutex::new(Pipeline {
        updater: updater(),
        offer: None,
        staged: None,
    }));
    let checking = pipeline.clone();
    let staging = pipeline.clone();
    let scheduled = pipeline.clone();
    let app = app
        .task(OTA_CHECK, move || {
            checking.lock().map_err(|e| e.to_string())?.check()
        })
        .task(OTA_STAGE, move || {
            staging.lock().map_err(|e| e.to_string())?.stage()
        })
        .task(OTA_INSTALL, move || {
            pipeline.lock().map_err(|e| e.to_string())?.install()
        });
    if is_demo() {
        return app;
    }
    app.worker(
        Worker::new(
            OTA_AUTO_CHECK,
            Duration::from_secs(6 * 60 * 60),
            move || {
                let mut pipeline = scheduled.try_lock().ok()?;
                if pipeline.staged.is_some() {
                    return None;
                }
                Some(
                    pipeline
                        .check()
                        .unwrap_or_else(|error| format!("none\n{error}")),
                )
            },
        )
        .start_immediately(),
    )
}

struct Pipeline {
    updater: Result<Updater, String>,
    offer: Option<Offer>,
    staged: Option<StagedUpdate>,
}

impl Pipeline {
    fn check(&mut self) -> Result<String, String> {
        self.offer = None;
        self.staged = None;
        let check = self.updater.as_ref().map_err(String::clone)?.check()?;
        let count = check
            .sources
            .iter()
            .filter(|source| source.result.is_ok())
            .count();
        let mut report = match &check.offer {
            Some(offer) => format!("offer\nVersion {} available", offer.version()),
            None if count == 0 => "none\nNo trusted source responded".into(),
            None => "none\nYou have the latest available version".into(),
        };
        for source in check.sources {
            let location = source.url.strip_prefix("https://").unwrap_or(&source.url);
            let site = location.split('/').next().unwrap_or(location);
            let result = match source.result {
                Ok(version) => format!("signed index · {version}"),
                Err(e) => e,
            };
            report.push_str(&format!("\n{site}  ·  {result}"));
        }
        self.offer = check.offer;
        Ok(report)
    }

    fn stage(&mut self) -> Result<String, String> {
        self.staged = None;
        let offer = self.offer.as_ref().ok_or("check for an update first")?;
        #[cfg(target_os = "ios")]
        return offer.app_store_url().map(str::to_owned);
        #[cfg(not(target_os = "ios"))]
        {
            let update = offer.stage()?;
            let message = format!(
                "Version {} staged · package size and SHA-256 verified",
                update.version()
            );
            self.staged = Some(update);
            Ok(message)
        }
    }

    fn install(&self) -> Result<String, String> {
        if is_demo() {
            return Err("the offline fixture is a test payload".into());
        }
        self.staged
            .as_ref()
            .ok_or("stage the package first")?
            .install()?;
        Ok(if cfg!(target_os = "macos") {
            "Installer closed. Relaunch the installed app to check its version."
        } else if cfg!(target_os = "android") {
            "Package handed to Android. Confirm the update in the system installer."
        } else {
            "Windows accepted the signed package. Quit and reopen the app to finish the update."
        }
        .into())
    }
}

fn updater() -> Result<Updater, String> {
    if let Some(sources) = option_env!("FFCRATE_OTA_SOURCES") {
        let channel = option_env!("FFCRATE_OTA_CHANNEL").unwrap_or("stable");
        let mut config = Config::new(APP, channel, installed().parse()?);
        for source in sources
            .split(';')
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            config = config.source(source);
        }
        let keys = option_env!("FFCRATE_OTA_PUBLIC_KEY")
            .ok_or("build with FFCRATE_OTA_PUBLIC_KEY to use HTTPS feeds")?;
        for key in keys.split(';') {
            config = config.public_key(key.trim())?;
        }
        Updater::new(config)
    } else {
        Ok(fixture(Version(0, 1, 0, 0))?.transport(Offline))
    }
}

fn fixture(installed: Version) -> Result<Updater, String> {
    #[cfg(any(target_os = "ios", target_os = "android"))]
    return Updater::new(
        Config::new(APP, "mobile-test", installed)
            .source(SECOND)
            .source(OFFLINE)
            .public_key(KEY.trim())?,
    );
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    Updater::new(
        Config::new(APP, "fixture", installed)
            .source(FIRST)
            .source(OFFLINE)
            .source(SECOND)
            .public_key(KEY.trim())?,
    )
}

struct Offline;
impl Transport for Offline {
    fn download(&self, url: &str, destination: &Path, limit: u64) -> Result<(), String> {
        let bytes = match url {
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            FIRST => OLDER,
            SECOND => LATEST,
            "https://payload.storybook.invalid/latest"
            | "https://payload.storybook.invalid/older"
            | "https://storybook.invalid/sample.apk" => PAYLOAD,
            _ => return Err("mirror unavailable".into()),
        };
        if bytes.len() as u64 > limit {
            return Err("fixture exceeds size limit".into());
        }
        std::fs::write(destination, bytes).map_err(|e| e.to_string())
    }
}

#[cfg(all(test, any(target_os = "macos", target_os = "windows")))]
mod tests {
    use super::*;

    #[test]
    fn offline_setup_checks_the_signed_target_packet_without_a_transport() {
        let setup = |installed| {
            Config::new(APP, "fixture", installed)
                .public_key(KEY.trim())
                .unwrap()
        };
        let current = setup(Version(0, 1, 0, 0));
        use ffcrate::ota::{PackageProgress, stage_offline_with_progress};
        let mut progress = Vec::new();
        let staged = stage_offline_with_progress(&current, LATEST, PAYLOAD, |event| {
            progress.push(event);
        })
        .unwrap();
        assert_eq!(staged.version(), Version(0, 3, 0, 0));
        let total = PAYLOAD.len() as u64;
        assert_eq!(
            progress.first(),
            Some(&PackageProgress::Transfer { bytes: 0, total })
        );
        assert_eq!(
            progress[progress.len() - 2],
            PackageProgress::Transfer {
                bytes: total,
                total
            }
        );
        assert_eq!(progress.last(), Some(&PackageProgress::Verify));
        #[cfg(target_os = "macos")]
        {
            use ffcrate::ota::InstallProgress;
            let mut installation = Vec::new();
            assert!(
                staged
                    .install_now(|phase| installation.push(phase))
                    .is_err()
            );
            assert_eq!(installation, [InstallProgress::Verify]);
        }
        let mut tampered = PAYLOAD.to_vec();
        tampered[0] ^= 1;
        assert!(ffcrate::ota::stage_offline(&current, LATEST, &tampered[..]).is_err());
        assert!(ffcrate::ota::stage_offline(&setup(staged.version()), LATEST, PAYLOAD).is_err());
    }

    #[test]
    fn native_crypto_selects_the_newest_signed_feed_and_hashes_the_package() {
        let check = fixture(Version(0, 1, 0, 0))
            .unwrap()
            .transport(Offline)
            .check()
            .unwrap();
        assert!(check.sources[1].result.is_err());
        let offer = check.offer.unwrap();
        assert_eq!(offer.version(), Version(0, 3, 0, 0));
        let mut progress = Vec::new();
        let staged = offer
            .stage_with_progress(|event| progress.push(event))
            .unwrap();
        assert_eq!(staged.version(), offer.version());
        assert_eq!(
            progress.last(),
            Some(&ffcrate::ota::PackageProgress::Verify)
        );
        let current = fixture(Version(0, 3, 0, 0))
            .unwrap()
            .transport(Offline)
            .check()
            .unwrap();
        assert!(current.offer.is_none());
    }

    struct Corrupt {
        metadata: bool,
    }
    impl Transport for Corrupt {
        fn download(&self, url: &str, destination: &Path, limit: u64) -> Result<(), String> {
            Offline.download(url, destination, limit)?;
            if (self.metadata && url == SECOND)
                || (!self.metadata && url == "https://payload.storybook.invalid/latest")
            {
                let mut bytes = std::fs::read(destination).unwrap();
                let at = bytes.len() - 2;
                bytes[at] ^= 1;
                std::fs::write(destination, bytes).unwrap();
            }
            Ok(())
        }
    }

    #[test]
    fn tampered_indices_and_packages_are_rejected_even_with_a_working_mirror() {
        let inspect = |metadata| {
            fixture(Version(0, 1, 0, 0))
                .unwrap()
                .transport(Corrupt { metadata })
                .check()
                .unwrap()
        };
        let bad_index = inspect(true);
        assert!(
            bad_index.sources[2]
                .result
                .as_ref()
                .unwrap_err()
                .contains("signature")
        );
        assert_eq!(bad_index.offer.unwrap().version(), Version(0, 2, 0, 0));
        let bad_archive = inspect(false).offer.unwrap();
        assert_eq!(bad_archive.version(), Version(0, 3, 0, 0));
        assert_eq!(bad_archive.stage().unwrap().version(), Version(0, 2, 0, 0));
    }
}
