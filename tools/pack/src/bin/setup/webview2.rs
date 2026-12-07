//! Install Microsoft's Evergreen prerequisite before deploying the application.

use ffcrate_webview::evergreen;
use std::{
    ffi::c_void,
    fs::{self, File, OpenOptions},
    io::Write,
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
    process::Command,
    ptr::{null, null_mut},
    time::{SystemTime, UNIX_EPOCH},
};

const BOOTSTRAPPER_LIMIT: u64 = 8 * 1024 * 1024;
const CACHE_ONLY_URL_RETRIEVAL: u32 = 0x1000;

pub(super) enum Progress {
    Download,
    Install,
}

pub(super) fn install_if_missing(
    payload: &[u8],
    mut report: impl FnMut(Progress),
) -> Result<(), String> {
    if evergreen::installed() {
        return Ok(());
    }
    let scratch = Scratch::new()?;
    if payload.is_empty() {
        let path = scratch.0.join("MicrosoftEdgeWebview2Setup.exe");
        report(Progress::Download);
        download_bootstrapper(&path)?;
        install_verified(&path, false, || report(Progress::Install))
    } else {
        if payload.len() < BOOTSTRAPPER_LIMIT as usize || !payload.starts_with(b"MZ") {
            return Err(
                "The full Evergreen Standalone Installer is missing from this package.".into(),
            );
        }
        let path = scratch
            .0
            .join("MicrosoftEdgeWebView2RuntimeInstallerX64.exe");
        report(Progress::Install);
        File::create_new(&path)
            .map_err(error_text)?
            .write_all(payload)
            .map_err(error_text)?;
        install_verified(&path, true, || {})
    }
}

#[cfg(feature = "webview2-bootstrapper")]
fn download_bootstrapper(path: &Path) -> Result<(), String> {
    File::create_new(path).map_err(error_text)?;
    ffcrate_http::download(evergreen::BOOTSTRAPPER_URL, path, BOOTSTRAPPER_LIMIT, false)
}

#[cfg(not(feature = "webview2-bootstrapper"))]
fn download_bootstrapper(_: &Path) -> Result<(), String> {
    Err("This installer does not include WebView2 download support.".into())
}

fn install_verified(path: &Path, offline: bool, ready: impl FnOnce()) -> Result<(), String> {
    // Keep the verified file read-only to other processes until CreateProcess opens it.
    let locked = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(path)
        .map_err(error_text)?;
    verify_microsoft(path, &locked, offline)?;
    if evergreen::installed() {
        return Ok(());
    }
    ready();
    let mut setup = Command::new(path)
        .current_dir(path.parent().ok_or("WebView2 setup directory is missing")?)
        .args(["/silent", "/install"])
        .spawn()
        .map_err(error_text)?;
    drop(locked);
    let status = setup.wait().map_err(error_text)?;
    if evergreen::installed() {
        return Ok(());
    }
    Err(format!(
        "Evergreen setup exited with {status} and did not register the Runtime."
    ))
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(error_text)?
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("ffcrate-webview2-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).map_err(error_text)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn error_text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

type Handle = *mut c_void;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

const AUTHENTICODE: Guid = Guid(
    0x00aa_c56b,
    0xcd44,
    0x11d0,
    [0x8c, 0xc2, 0x00, 0xc0, 0x4f, 0xc2, 0x95, 0xee],
);

#[repr(C)]
struct TrustFile {
    size: u32,
    path: *const u16,
    file: Handle,
    known_subject: *const Guid,
}

#[repr(C)]
struct TrustData {
    size: u32,
    policy_data: Handle,
    client: Handle,
    ui: u32,
    revocation_checks: u32,
    choice: u32,
    file: *const TrustFile,
    action: u32,
    state: Handle,
    url: *const u16,
    flags: u32,
    ui_context: u32,
    signature_settings: Handle,
}

#[repr(C)]
struct ProviderCertificate {
    size: u32,
    certificate: Handle,
}

#[link(name = "wintrust")]
unsafe extern "system" {
    fn WinVerifyTrust(window: Handle, action: *const Guid, data: *mut TrustData) -> i32;
    fn WTHelperProvDataFromStateData(state: Handle) -> Handle;
    fn WTHelperGetProvSignerFromChain(
        data: Handle,
        index: u32,
        counter_signer: i32,
        counter_index: u32,
    ) -> Handle;
    fn WTHelperGetProvCertFromChain(signer: Handle, index: u32) -> *const ProviderCertificate;
}

#[link(name = "crypt32")]
unsafe extern "system" {
    fn CertGetNameStringW(
        cert: Handle,
        kind: u32,
        flags: u32,
        attribute: *const c_void,
        name: *mut u16,
        capacity: u32,
    ) -> u32;
}

fn verify_microsoft(path: &Path, locked: &File, offline: bool) -> Result<(), String> {
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let file = TrustFile {
        size: size_of::<TrustFile>() as u32,
        path: path.as_ptr(),
        file: locked.as_raw_handle(),
        known_subject: null(),
    };
    let mut data = TrustData {
        size: size_of::<TrustData>() as u32,
        policy_data: null_mut(),
        client: null_mut(),
        ui: 2, // WTD_UI_NONE
        revocation_checks: 0,
        choice: 1, // WTD_CHOICE_FILE
        file: &file,
        action: 1, // WTD_STATEACTION_VERIFY
        state: null_mut(),
        url: null(),
        flags: if offline { CACHE_ONLY_URL_RETRIEVAL } else { 0 },
        ui_context: 0,
        signature_settings: null_mut(),
    };
    let status = unsafe { WinVerifyTrust(-1_isize as Handle, &AUTHENTICODE, &mut data) };
    let microsoft = status == 0 && microsoft_signer(data.state);
    data.action = 2; // WTD_STATEACTION_CLOSE
    unsafe { WinVerifyTrust(-1_isize as Handle, &AUTHENTICODE, &mut data) };
    if status != 0 {
        return Err(format!(
            "Evergreen installer signature verification failed ({:#010x}).",
            status as u32
        ));
    }
    microsoft
        .then_some(())
        .ok_or_else(|| "Evergreen installer was not signed by Microsoft Corporation.".into())
}

fn microsoft_signer(state: Handle) -> bool {
    unsafe {
        let provider = WTHelperProvDataFromStateData(state);
        if provider.is_null() {
            return false;
        }
        let signer = WTHelperGetProvSignerFromChain(provider, 0, 0, 0);
        if signer.is_null() {
            return false;
        }
        let Some(leaf) = WTHelperGetProvCertFromChain(signer, 0).as_ref() else {
            return false;
        };
        let mut name = [0_u16; 128];
        let count = CertGetNameStringW(
            leaf.certificate,
            3,
            0,
            c"2.5.4.10".as_ptr().cast(),
            name.as_mut_ptr(),
            name.len() as u32,
        ) as usize;
        count > 1
            && count <= name.len()
            && name[..count - 1]
                .iter()
                .copied()
                .eq("Microsoft Corporation".encode_utf16())
    }
}
