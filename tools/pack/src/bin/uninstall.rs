#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
use ffcrate_pack::windows_install as local;

#[cfg(windows)]
include!(concat!(env!("OUT_DIR"), "/setup-data.rs"));

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let cleanup = arguments.iter().any(|arg| arg == "--complete");
    let quiet = arguments.iter().any(|arg| arg == "/S");
    let manifest = ffcrate_pack::Manifest::decode(CONFIG);
    let result = manifest
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|manifest| local::run_uninstaller(manifest, cleanup, quiet));
    if let Err(error) = result {
        if !quiet {
            let title = manifest
                .as_ref()
                .map_or("FFCrate", |item| item.name.as_str());
            local::message(title, &error, 0x10);
        }
        std::process::ExitCode::FAILURE
    } else {
        std::process::ExitCode::SUCCESS
    }
}

#[cfg(not(windows))]
fn main() {}
