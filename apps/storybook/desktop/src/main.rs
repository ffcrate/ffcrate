#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use ffcrate::{
    Model, Scene, WindowSpec,
    desktop::{Application, MenuBarExtra, Worker},
};
use ffcrate_gallery_scene::{Gallery, WORKER_EVENT, WORKLET_PROGRAM, demo_links, main_window};
use std::{path::PathBuf, time::Duration};

use ffcrate_gallery_scene::updates_host as updates;

fn assets() -> PathBuf {
    if let Some(dir) = std::env::var_os("FFCRATE_ASSET_DIR") {
        return dir.into();
    }
    if let Ok(executable) = std::env::current_exe()
        && let Some(dir) = executable.parent()
    {
        for candidate in [dir.join("assets"), dir.join("../Resources")] {
            if candidate.join("press.png").is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets")
}

#[cfg(target_os = "windows")]
const NOTIFICATION_IDENTITY: &str = "local.factory.ffcrate.storybook";

fn main() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--register-notifications")
    {
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        ffcrate::desktop::register_deep_link(&demo_links(), &executable)?;
        return ffcrate::desktop::register_notifications(
            NOTIFICATION_IDENTITY,
            "FFCrate Storybook",
            executable,
        );
    }
    #[cfg(target_os = "windows")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--register-deep-links")
    {
        return ffcrate::desktop::register_deep_link(
            &demo_links(),
            std::env::current_exe().map_err(|error| error.to_string())?,
        );
    }
    let assets = assets();
    let brand = assets.join("brand/ffcrate-64.png");
    let brand = if brand.is_file() {
        brand
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../assets/brand/ffcrate-64.png")
    };
    let mut model = Model::default();
    model.set("image", assets.join("press.png").to_string_lossy());
    model.set(
        "sample-video",
        assets.join("sample-motion.mp4").to_string_lossy(),
    );
    model.set(
        "sample-pdf",
        assets.join("sample-report.pdf").to_string_lossy(),
    );
    model.set(
        "sample-audio",
        assets.join("sample-tone.wav").to_string_lossy(),
    );
    model.set("brand", brand.to_string_lossy());
    let registered = ffcrate::desktop::register_font(assets.join("ffcrate-display.ttf"));
    if registered.is_ok() {
        model.set("custom_font", "FFCrate Display");
    }
    for path in ["ffcrate-nav.ttf", "ffcrate-controls.ttf"] {
        ffcrate::desktop::register_font(assets.join(path))?;
    }
    if let Some(path) = std::env::var_os("FFCRATE_FONT") {
        ffcrate::desktop::register_font(PathBuf::from(path))?;
        if let Ok(family) = std::env::var("FFCRATE_FONT_FAMILY") {
            model.set("custom_font", family);
        }
    }
    model.set(
        "ota_mode",
        if updates::is_demo() {
            "fixture"
        } else {
            "live"
        },
    );
    model.set("ota_version", updates::installed());
    if let Ok(preview) = std::env::var("FFCRATE_STORYBOOK_WEB_URL") {
        model.set("browser.preview", preview);
    }
    #[cfg(debug_assertions)]
    let monitor = ffcrate::devtools::ThreadMonitor::default();

    #[cfg(all(feature = "live", debug_assertions))]
    {
        use ffcrate::live::{Reloadable, Watch};
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .canonicalize()
            .map_err(|e| e.to_string())?;
        let target = ["CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR"]
            .into_iter()
            .find_map(|name| std::env::var_os(name).filter(|directory| !directory.is_empty()))
            .map_or_else(|| PathBuf::from("target"), PathBuf::from);
        let watch = Watch::new(root, "ffcrate-gallery-live-scene")
            .target_dir(target)
            .path("Cargo.toml")
            .path("Cargo.lock")
            .path(".cargo/config.toml")
            .path("crates")
            .path("db")
            .path("files")
            .path("phone")
            .path("tools/icon-font")
            .path("tools/preview")
            .path("apps/storybook/scene")
            .path("apps/storybook/dev-scene")
            .monitor(monitor.clone());
        model.set("development", "live");
        launch(Reloadable::new(Gallery, watch), model, monitor)
    }
    #[cfg(not(all(feature = "live", debug_assertions)))]
    launch(
        Gallery,
        model,
        #[cfg(debug_assertions)]
        monitor,
    )
}

fn launch(
    scene: impl Scene + 'static,
    mut model: Model,
    #[cfg(debug_assertions)] monitor: ffcrate::devtools::ThreadMonitor,
) -> Result<(), String> {
    let panel = MenuBarExtra::new(
        "FFCrate",
        WindowSpec::new("Factory activity", "status", 389, 225),
    );
    let mut ticks = 0_u64;
    let worker = Worker::new(WORKER_EVENT, Duration::from_secs(2), move || {
        ticks += 1;
        Some(ticks.to_string())
    });
    let app = Application::new(scene).deep_links(demo_links());
    #[cfg(target_os = "windows")]
    let app = app.windows_share_target(
        "local.factory.ffcrate.storybook",
        "/files-and-transfers/?shared=1",
    );
    let app = ffcrate_gallery_scene::studio_host::attach(
        app.menu_bar_extra(panel)
            .worker(worker)
            .worklet(ffcrate_gallery_scene::LOAD_PROGRAM, load_thread)
            .worklet(WORKLET_PROGRAM, |context, input| {
                let batches = input
                    .parse::<u32>()
                    .map_err(|_| "invalid sample workload")?
                    .clamp(1, 128);
                let mut total = 0_u64;
                for batch in 0..batches {
                    if context.cancelled() {
                        return Ok(String::new());
                    }
                    for part in 0..5000_u64 {
                        total = total.wrapping_add((part + u64::from(batch)) % 691);
                    }
                    context.report(((batch + 1) * 100 / batches).to_string());
                    std::thread::sleep(Duration::from_millis(22));
                }
                Ok(format!(
                    "Processed {} sample rows · total {total}",
                    batches * 5000
                ))
            }),
        &mut model,
        &std::env::temp_dir(),
    )?;
    #[cfg(target_os = "windows")]
    let app = app.notification_identity(NOTIFICATION_IDENTITY);
    let app = updates::configure(app.model(model));
    #[cfg(debug_assertions)]
    let app = app.devtools_with_monitor(monitor);
    #[cfg(all(debug_assertions, feature = "agent"))]
    let app = app.agent_from_launcher()?;
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--background")
    {
        app.run_background_with_home(main_window())
    } else {
        app.run(main_window())
    }
}

fn load_thread(context: ffcrate::desktop::WorkletContext, input: String) -> Result<String, String> {
    let seconds = match input.as_str() {
        "30" => 30,
        "45" => 45,
        _ => return Err("Unknown sample duration".into()),
    };
    let start = std::time::Instant::now();
    let mut next_report = 1;
    let mut checksum = 1;
    let mut batches = 0_u64;
    loop {
        if context.cancelled() {
            return Ok(String::new());
        }
        checksum = ffcrate_gallery_scene::load_batch(checksum);
        batches += 1;
        let elapsed = start.elapsed().as_secs();
        if elapsed >= next_report {
            let message =
                format!("{elapsed} / {seconds} s · {batches} batches · checksum {checksum:08x}");
            if elapsed >= seconds {
                return Ok(message);
            }
            context.report(message);
            next_report = elapsed + 1;
        }
    }
}
