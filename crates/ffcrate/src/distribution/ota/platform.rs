#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "apple_crypto.rs"]
mod apple_crypto;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod native;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod native;
#[cfg(target_os = "ios")]
#[path = "ios.rs"]
mod native;
#[cfg(target_os = "android")]
#[path = "android.rs"]
mod native;
#[cfg(not(any(
    target_os = "macos",
    target_os = "windows",
    target_os = "ios",
    target_os = "android"
)))]
#[path = "unsupported.rs"]
mod native;

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(super) use apple_crypto::{sha256, verify};
pub(super) use ffcrate_http::download;
#[cfg(target_os = "macos")]
pub(super) use native::check_installer;
pub(super) use native::install;
#[cfg(target_os = "windows")]
pub(super) use native::install_volumes;
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
pub(super) use native::{sha256, verify};

pub(super) fn target() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("macos-aarch64"),
        ("macos", "x86_64") => Some("macos-x86_64"),
        ("windows", "aarch64") => Some("windows-aarch64"),
        ("windows", "x86_64") => Some("windows-x86_64"),
        ("ios", _) => Some("ios-aarch64"),
        ("android", "aarch64") => Some("android-aarch64"),
        ("android", "x86_64") => Some("android-x86_64"),
        _ => None,
    }
}

pub(super) fn extension() -> Result<&'static str, String> {
    match std::env::consts::OS {
        "macos" => Ok("pkg"),
        "windows" => Ok("msix"),
        "android" => Ok("apk"),
        _ => Err("this platform installs updates through its distribution service".into()),
    }
}
