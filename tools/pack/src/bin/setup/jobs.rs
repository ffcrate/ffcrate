use ffcrate::{
    desktop::{SharedValue, WorkletContext},
    ota::{
        InstallProgress, InstallVolume, PackageProgress, SourceProgress, StagedUpdate, Updater,
        stage_offline_with_progress,
    },
};
use ffcrate_pack::{Delivery, Manifest};
use std::{fs, fs::File, path::PathBuf, sync::Mutex};

use super::{INDEX, INSTALL_WITH_DESKTOP, PACKAGE, progress::Timeline};
#[cfg(windows)]
use super::{LOADER, UNINSTALLER, local};
#[cfg(all(windows, feature = "webview2-runtime"))]
use {
    super::{RUNTIME, webview2},
    ffcrate_pack::localization::Text,
};

pub(super) fn resources() -> Result<PathBuf, String> {
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(executable
        .parent()
        .ok_or("installer has no resource directory")?
        .join("../Resources"))
}

enum Preparation {
    Source(SourceProgress),
    Package(PackageProgress),
}

fn prepare(
    manifest: &Manifest,
    mut report: impl FnMut(Preparation),
) -> Result<StagedUpdate, String> {
    let config = manifest.config()?;
    match manifest.delivery {
        Delivery::Online => {
            let check = Updater::new(config)?
                .check_with_progress(|source| report(Preparation::Source(source)))?;
            if let Some(offer) = check.offer {
                offer.stage_with_progress(|package| report(Preparation::Package(package)))
            } else if check.sources.iter().all(|source| source.result.is_err()) {
                let reason = check
                    .sources
                    .first()
                    .and_then(|source| source.result.as_ref().err());
                Err(format!(
                    "setup/no-verified-package\n{}",
                    reason.map_or("", String::as_str)
                ))
            } else {
                Err("setup/no-new-package".into())
            }
        }
        Delivery::Offline if !INDEX.is_empty() && !PACKAGE.is_empty() => {
            stage_offline_with_progress(&config, INDEX, PACKAGE, |event| {
                report(Preparation::Package(event))
            })
        }
        Delivery::Offline => {
            let resources = resources()?;
            let signed = fs::read(resources.join("package.ffcrate")).map_err(|e| e.to_string())?;
            let file = File::open(resources.join("application.pkg")).map_err(|e| e.to_string())?;
            stage_offline_with_progress(&config, &signed, file, |event| {
                report(Preparation::Package(event))
            })
        }
        Delivery::OfflineExe => Err("Invalid operation for an embedded application.".into()),
    }
}

pub(super) enum Prepared {
    Signed(StagedUpdate),
    #[cfg(windows)]
    Local,
}

impl Prepared {
    fn version(&self, _manifest: &Manifest) -> String {
        match self {
            Self::Signed(package) => package.version().to_string(),
            #[cfg(windows)]
            Self::Local => _manifest.installed.to_string(),
        }
    }
}

pub(super) fn run_job(
    manifest: &Manifest,
    stage: &Mutex<Option<Prepared>>,
    shared: &SharedValue<Timeline>,
    context: &WorkletContext,
    input: &str,
) -> Result<String, String> {
    let mut timeline = shared.snapshot();
    let publish = |timeline: &Timeline| {
        shared.set(timeline.clone());
        context.report("");
    };
    let (job, volume) = input.split_once('\n').unwrap_or((input, ""));
    match job {
        "prepare" => {
            let package = if manifest.delivery == Delivery::OfflineExe {
                #[cfg(windows)]
                {
                    timeline.package(PackageProgress::Verify);
                    publish(&timeline);
                    local::validate(manifest, PACKAGE, LOADER, UNINSTALLER)?;
                    Prepared::Local
                }
                #[cfg(not(windows))]
                return Err("This installer runs on Windows.".into());
            } else {
                let package = prepare(manifest, |event| {
                    match event {
                        Preparation::Source(source) => timeline.source(source),
                        Preparation::Package(package) => timeline.package(package),
                    }
                    publish(&timeline);
                })?;
                #[cfg(windows)]
                {
                    timeline.volumes = ffcrate::ota::install_volumes().unwrap_or_default();
                }
                Prepared::Signed(package)
            };
            timeline.staged();
            let version = package.version(manifest);
            *stage.lock().map_err(|_| "setup/state-unavailable")? = Some(package);
            publish(&timeline);
            Ok(version)
        }
        "install" | INSTALL_WITH_DESKTOP => {
            let volume = if volume.is_empty() {
                None
            } else {
                Some(
                    timeline
                        .volumes
                        .iter()
                        .find(|entry| entry.path == volume)
                        .ok_or("setup/store-unavailable")?
                        .clone(),
                )
            };
            let package = stage
                .lock()
                .map_err(|_| "setup/state-unavailable")?
                .take()
                .ok_or("setup/verify-first")?;
            #[cfg(all(windows, feature = "webview2-runtime"))]
            if manifest.webview2 {
                let payload = if manifest.delivery == Delivery::OfflineExe {
                    RUNTIME
                } else {
                    &[]
                };
                webview2::install_if_missing(payload, |progress| {
                    let status = match progress {
                        webview2::Progress::Download => Text::DownloadingWebView2,
                        webview2::Progress::Install => Text::InstallingWebView2,
                    };
                    timeline.install_webview2(status);
                    publish(&timeline);
                })
                .map_err(|error| format!("setup/webview2-failed\n{error}"))?;
            }
            match &package {
                Prepared::Signed(package) => {
                    apply(package, volume.as_ref(), |event| {
                        timeline.install(event);
                        publish(&timeline);
                    })?;
                }
                #[cfg(windows)]
                Prepared::Local => {
                    timeline.install(InstallProgress::Apply);
                    publish(&timeline);
                    local::install(
                        manifest,
                        PACKAGE,
                        LOADER,
                        UNINSTALLER,
                        job == INSTALL_WITH_DESKTOP,
                    )?;
                }
            }
            timeline.finish();
            publish(&timeline);
            Ok(package.version(manifest))
        }
        _ => Err("Unknown setup operation".into()),
    }
}

fn apply(
    package: &StagedUpdate,
    volume: Option<&InstallVolume>,
    report: impl FnMut(InstallProgress),
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    if let Some(volume) = volume {
        return package.install_on_volume(volume, report);
    }
    #[cfg(not(target_os = "windows"))]
    if volume.is_some() {
        return Err("Package store selection is available on Windows".into());
    }
    package.install_now(report)
}
