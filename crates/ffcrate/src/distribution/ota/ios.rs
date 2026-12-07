use std::path::Path;

pub(crate) fn install(
    _: &Path,
    _: &super::super::Release,
    _: bool,
    _: Option<&str>,
) -> Result<(), String> {
    Err("open the authenticated App Store link to update iOS".into())
}
