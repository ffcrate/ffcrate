use std::{
    ffi::c_void,
    fs::File,
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    ptr::{null, null_mut},
};

type Handle = *mut c_void;

#[link(name = "bcrypt")]
unsafe extern "system" {
    fn BCryptOpenAlgorithmProvider(
        handle: *mut Handle,
        algorithm: *const u16,
        implementation: *const u16,
        flags: u32,
    ) -> i32;
    fn BCryptCloseAlgorithmProvider(handle: Handle, flags: u32) -> i32;
    fn BCryptCreateHash(
        algorithm: Handle,
        hash: *mut Handle,
        buffer: *mut u8,
        capacity: u32,
        secret: *const u8,
        secret_len: u32,
        flags: u32,
    ) -> i32;
    fn BCryptHashData(hash: Handle, bytes: *const u8, length: u32, flags: u32) -> i32;
    fn BCryptFinishHash(hash: Handle, bytes: *mut u8, length: u32, flags: u32) -> i32;
    fn BCryptDestroyHash(hash: Handle) -> i32;
    fn BCryptImportKeyPair(
        algorithm: Handle,
        import: Handle,
        kind: *const u16,
        key: *mut Handle,
        bytes: *const u8,
        length: u32,
        flags: u32,
    ) -> i32;
    fn BCryptVerifySignature(
        key: Handle,
        padding_info: *const *const u16,
        hash: *const u8,
        hash_len: u32,
        signature: *const u8,
        signature_len: u32,
        flags: u32,
    ) -> i32;
    fn BCryptDestroyKey(key: Handle) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

struct Algorithm(Handle);
impl Algorithm {
    fn open(name: &str) -> Result<Self, String> {
        let mut handle = null_mut();
        cng(unsafe { BCryptOpenAlgorithmProvider(&mut handle, wide(name).as_ptr(), null(), 0) })?;
        Ok(Self(handle))
    }
}
impl Drop for Algorithm {
    fn drop(&mut self) {
        unsafe {
            BCryptCloseAlgorithmProvider(self.0, 0);
        }
    }
}

struct Hash(Handle);
impl Drop for Hash {
    fn drop(&mut self) {
        unsafe {
            BCryptDestroyHash(self.0);
        }
    }
}

fn cng(status: i32) -> Result<(), String> {
    (status >= 0)
        .then_some(())
        .ok_or_else(|| format!("Windows cryptography error 0x{:08X}", status as u32))
}

fn hash(mut input: impl Read) -> Result<[u8; 32], String> {
    let algorithm = Algorithm::open("SHA256")?;
    let mut handle = null_mut();
    cng(unsafe { BCryptCreateHash(algorithm.0, &mut handle, null_mut(), 0, null(), 0, 0) })?;
    let hash = Hash(handle);
    let mut bytes = [0; 32768];
    loop {
        let read = input.read(&mut bytes).map_err(super::super::io_error)?;
        if read == 0 {
            break;
        }
        cng(unsafe { BCryptHashData(hash.0, bytes.as_ptr(), read as u32, 0) })?;
    }
    let mut digest = [0; 32];
    cng(unsafe { BCryptFinishHash(hash.0, digest.as_mut_ptr(), digest.len() as u32, 0) })?;
    Ok(digest)
}

pub(crate) fn sha256(file: File) -> Result<[u8; 32], String> {
    hash(file)
}

pub(crate) fn verify(modulus: &[u8], message: &[u8], signature: &[u8]) -> bool {
    if signature.len() != modulus.len() {
        return false;
    }
    let (Ok(algorithm), Ok(digest)) = (Algorithm::open("RSA"), hash(message)) else {
        return false;
    };
    let mut blob = Vec::with_capacity(27 + modulus.len());
    for field in [
        0x3141_5352,
        modulus.len() as u32 * 8,
        3,
        modulus.len() as u32,
        0,
        0,
    ] {
        blob.extend_from_slice(&field.to_le_bytes());
    }
    blob.extend_from_slice(&[1, 0, 1]);
    blob.extend_from_slice(modulus);
    let mut key = null_mut();
    unsafe {
        if BCryptImportKeyPair(
            algorithm.0,
            null_mut(),
            wide("RSAPUBLICBLOB").as_ptr(),
            &mut key,
            blob.as_ptr(),
            blob.len() as u32,
            0,
        ) < 0
        {
            return false;
        }
        let digest_algorithm = wide("SHA256");
        let ok = BCryptVerifySignature(
            key,
            &digest_algorithm.as_ptr(),
            digest.as_ptr(),
            32,
            signature.as_ptr(),
            signature.len() as u32,
            2,
        ) >= 0;
        BCryptDestroyKey(key);
        ok
    }
}

fn powershell(script: &str) -> Result<Command, String> {
    let root = std::env::var_os("SystemRoot").ok_or("Windows SystemRoot is unavailable")?;
    let executable = PathBuf::from(root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut command = Command::new(executable);
    command
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ])
        .creation_flags(0x0800_0000);
    Ok(command)
}

pub(crate) fn install_volumes() -> Result<Vec<super::super::InstallVolume>, String> {
    use super::super::InstallVolume;
    let result = powershell(
        r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$default = (Get-AppxDefaultVolume).PackageStorePath
Get-AppxVolume -Online | ForEach-Object {
    $store = $_.PackageStorePath
    if ($store) { [Console]::WriteLine("{0}`t{1}", [int]($store -eq $default), $store) }
}
"#,
    )?
    .output()
    .map_err(super::super::io_error)?;
    if !result.status.success() {
        return Err("Windows could not list mounted package stores".into());
    }
    let output = String::from_utf8(result.stdout).map_err(|_| "invalid package store list")?;
    let mut volumes: Vec<_> = output
        .lines()
        .filter_map(|line| {
            let (default, path) = line.split_once('\t')?;
            (matches!(default, "0" | "1")
                && Path::new(path).is_absolute()
                && !path.chars().any(char::is_control))
            .then(|| InstallVolume {
                path: path.to_owned(),
                is_default: default == "1",
            })
        })
        .collect();
    volumes.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.path.cmp(&b.path))
    });
    volumes.dedup_by(|a, b| a.path == b.path);
    Ok(volumes)
}

pub(crate) fn install(
    path: &Path,
    _: &super::super::Release,
    defer: bool,
    volume: Option<&str>,
) -> Result<(), String> {
    let script = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$arguments = @{Path = $env:FFCRATE_STAGED_MSIX}
if ($env:FFCRATE_MSIX_STORE) {
    $volume = Get-AppxVolume -Online | Where-Object { $_.PackageStorePath -eq $env:FFCRATE_MSIX_STORE } | Select-Object -First 1
    if (!$volume) { throw 'The selected package store is no longer available.' }
    $arguments.Volume = $volume
}
if ($env:FFCRATE_MSIX_DEFER) { $arguments.DeferRegistrationWhenPackagesAreInUse = $true }
Add-AppxPackage @arguments
"#;
    let mut command = powershell(script)?;
    command
        .env("FFCRATE_STAGED_MSIX", path)
        .env_remove("FFCRATE_MSIX_STORE")
        .env_remove("FFCRATE_MSIX_DEFER");
    if let Some(volume) = volume {
        command.env("FFCRATE_MSIX_STORE", volume);
    }
    if defer {
        command.env("FFCRATE_MSIX_DEFER", "1");
    }
    let result = command.output().map_err(super::super::io_error)?;
    if !result.status.success() {
        return Err(format!(
            "Windows refused the MSIX: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        ));
    }
    Ok(())
}
