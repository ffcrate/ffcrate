#![cfg(any(target_os = "ios", target_os = "android"))]

use std::{
    path::Path,
    time::{Duration, Instant},
};

use ffcrate::{
    Model, Scene, WindowSpec,
    mobile::{Application, Worker, WorkletContext, register_font},
};
use ffcrate_gallery_scene::{
    LOAD_PROGRAM, MobileGallery, WORKER_EVENT, WORKLET_PROGRAM, studio_host,
};

#[cfg(debug_assertions)]
mod platform_check;

const BACKGROUND_SAMPLE: &str = "local.factory.ffcrate.storybook.refresh";

fn register_background_sample() -> Result<(), String> {
    ffcrate::mobile::background::register(BACKGROUND_SAMPLE, |context| {
        if context.cancelled() {
            return Ok(());
        }
        let paths = ffcrate::mobile::paths().map_err(|error| error.to_string())?;
        let marker = paths
            .cache
            .file("storybook-background.txt")
            .map_err(|error| error.to_string())?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| error.to_string())?;
        marker
            .write(format!("Background job completed at {}", now.as_secs()))
            .map_err(|error| error.to_string())
    })
}

fn application(assets: &Path, cache: &Path) -> Result<Application<impl Scene + 'static>, String> {
    for name in [
        "ffcrate-display.ttf",
        "ffcrate-nav.ttf",
        "ffcrate-controls.ttf",
    ] {
        register_font(assets.join(name))?;
    }
    let mut model = Model::default();
    model.set("storybook.platform", "mobile");
    model.set("appearance", "light");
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
    model.set(
        "brand",
        assets.join("brand/ffcrate-64.png").to_string_lossy(),
    );
    model.set("custom_font", "FFCrate Display");
    model.set("ota_platform", std::env::consts::OS);
    model.set(
        "ota_mode",
        if ffcrate_gallery_scene::updates_host::is_demo() {
            "fixture"
        } else {
            "live"
        },
    );
    model.set(
        "ota_version",
        ffcrate_gallery_scene::updates_host::installed(),
    );
    if let Some(url) = option_env!("FFCRATE_STORYBOOK_WEB_URL") {
        model.set("browser.preview", url);
    }
    let mut ticks = 0_u64;
    let worker = Worker::new(WORKER_EVENT, Duration::from_secs(2), move || {
        ticks += 1;
        Some(ticks.to_string())
    });
    let scene = MobileGallery;
    #[cfg(all(
        debug_assertions,
        feature = "live",
        any(target_os = "android", all(target_os = "ios", target_abi = "sim"))
    ))]
    let scene = ffcrate::live::Reloadable::staged(scene, cache.join("ffcrate-live"))
        .map_err(|error| error.to_string())?;
    let app = Application::new(scene)
        .deep_links(ffcrate_gallery_scene::demo_links())
        .menu_bar_extra(ffcrate::desktop::MenuBarExtra::new(
            "FFCrate",
            WindowSpec::new("Factory activity", "status", 389, 225),
        ))
        .worker(worker)
        .worklet(LOAD_PROGRAM, load_thread)
        .worklet(WORKLET_PROGRAM, background_sample);
    #[cfg(debug_assertions)]
    let app = {
        let icon = assets.join("brand/ffcrate-64.png");
        if option_env!("FFCRATE_MOBILE_PROBE") == Some("1") {
            let report =
                std::thread::scope(|scope| scope.spawn(|| platform_check::run(&icon)).join())
                    .map_err(|_| "device service probe panicked")?;
            model.set("mobile.check", "ready");
            model.set("mobile.check.result", report);
            #[cfg(target_os = "android")]
            if let Err(error) =
                ffcrate::mobile::background::schedule(BACKGROUND_SAMPLE, Duration::from_secs(600))
            {
                eprintln!("FFCrate background test: {error}");
            }
        }
        app.devtools()
            .task(ffcrate_gallery_scene::PLATFORM_CHECK, move || {
                Ok(platform_check::run(&icon))
            })
            .task(ffcrate_gallery_scene::BACKGROUND_CHECK, || {
                ffcrate::mobile::background::schedule(BACKGROUND_SAMPLE, Duration::from_secs(30))?;
                Ok("Background job submitted. The operating system chooses when to run it.".into())
            })
    };
    let app = studio_host::attach(app, &mut model, cache)?.model(model);
    #[cfg(all(debug_assertions, feature = "agent"))]
    let app = app.agent_from_launcher()?;
    Ok(ffcrate_gallery_scene::updates_host::configure(app))
}

fn main_window() -> WindowSpec {
    ffcrate_gallery_scene::main_window()
}

fn load_thread(context: WorkletContext, input: String) -> Result<String, String> {
    let seconds = match input.as_str() {
        "30" => 30,
        "45" => 45,
        _ => return Err("Unknown sample duration".into()),
    };
    let start = Instant::now();
    let mut last_report = 0;
    let mut checksum = 1;
    let mut batches = 0_u64;
    while !context.cancelled() {
        checksum = ffcrate_gallery_scene::load_batch(checksum);
        batches += 1;
        let elapsed = start.elapsed().as_secs();
        if elapsed <= last_report {
            continue;
        }
        let message =
            format!("{elapsed} / {seconds} s · {batches} batches · checksum {checksum:08x}");
        if elapsed >= seconds {
            return Ok(message);
        }
        context.report(message);
        last_report = elapsed;
    }
    Ok(String::new())
}

fn background_sample(context: WorkletContext, input: String) -> Result<String, String> {
    let batches = input
        .parse::<u32>()
        .map_err(|_| "invalid sample workload")?
        .clamp(1, 128);
    let mut total = 0;
    for batch in 0..batches {
        if context.cancelled() {
            return Ok(String::new());
        }
        for part in 0..5000_u64 {
            total += (part + u64::from(batch)) % 691;
        }
        context.report(((batch + 1) * 100 / batches).to_string());
        std::thread::sleep(Duration::from_millis(22));
    }
    Ok(format!(
        "Processed {} sample rows · total {total}",
        batches * 5000
    ))
}

#[cfg(target_os = "ios")]
pub fn run_ios() -> Result<(), String> {
    register_background_sample()?;
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let assets = exe
        .parent()
        .ok_or("iOS app bundle path is missing")?
        .join("assets");
    application(&assets, &std::env::temp_dir())?.run(main_window())
}

#[cfg(target_os = "android")]
fn attach_android(assets: &Path, cache: &Path) -> Result<ffcrate::mobile::AndroidSession, String> {
    application(assets, cache)?.attach_android(main_window())
}

/// # Safety
/// JNI_OnLoad is called by Android with its live JavaVM.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn JNI_OnLoad(
    vm: *mut std::ffi::c_void,
    _: *mut std::ffi::c_void,
) -> i32 {
    if register_background_sample().is_err() {
        return -1;
    }
    unsafe { ffcrate::mobile::register_android(vm, attach_android) }
}
