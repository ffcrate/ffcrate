use std::{fs::File, path::Path};

pub(crate) fn install(
    _: &Path,
    _: &super::super::Release,
    _: bool,
    _: Option<&str>,
) -> Result<(), String> {
    Err(unavailable())
}
pub(crate) fn sha256(_: File) -> Result<[u8; 32], String> {
    Err(unavailable())
}
pub(crate) fn verify(_: &[u8], _: &[u8], _: &[u8]) -> bool {
    false
}
fn unavailable() -> String {
    "OTA is available on macOS and Windows".into()
}
