use ffcrate_android_bridge as bridge;
use std::{fs::File, os::fd::AsRawFd, path::Path};

pub(crate) fn verify(modulus: &[u8], message: &[u8], signature: &[u8]) -> bool {
    if signature.len() != modulus.len() {
        return false;
    }
    let mut request = bridge::request(0);
    for field in [modulus, message, signature] {
        bridge::bytes(&mut request, field);
    }
    bridge::call(4, &request).is_ok_and(|result| result.get(1) == Some(&1))
}

pub(crate) fn sha256(file: File) -> Result<[u8; 32], String> {
    let mut request = bridge::request(1);
    request.extend_from_slice(&file.as_raw_fd().to_be_bytes());
    let result = bridge::call(4, &request)?;
    result[1..]
        .try_into()
        .map_err(|_| "invalid Android package digest".into())
}

pub(crate) fn install(
    path: &Path,
    _: &super::super::Release,
    _: bool,
    _: Option<&str>,
) -> Result<(), String> {
    let mut request = bridge::request(2);
    bridge::string(
        &mut request,
        path.to_str().ok_or("invalid APK staging path")?,
    );
    bridge::call(4, &request).map(|_| ())
}
