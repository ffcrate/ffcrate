const MAX_SHORTCUT_BYTES: usize = 64 * 1024;
const INVALID: &str = "The application receipt cannot be verified.";

#[derive(Debug, PartialEq, Eq)]
pub(super) struct DesktopShortcut {
    pub(super) filename: String,
    pub(super) contents: Vec<u8>,
}

pub(super) fn decode(bytes: &[u8], application: &str) -> Result<Option<DesktopShortcut>, String> {
    let remaining = bytes.strip_prefix(application.as_bytes()).ok_or(INVALID)?;
    if remaining.is_empty() {
        return Ok(None);
    }
    let entry = remaining.strip_prefix(b"\n").ok_or(INVALID)?;
    let end = entry
        .iter()
        .position(|&byte| byte == b'\n')
        .ok_or(INVALID)?;
    let filename = std::str::from_utf8(&entry[..end]).map_err(|_| INVALID)?;
    let contents = &entry[end + 1..];
    if filename.len() > 512
        || !filename.ends_with(".lnk")
        || filename.starts_with(['.', ' '])
        || filename.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || filename.chars().any(char::is_control)
        || contents.is_empty()
        || contents.len() > MAX_SHORTCUT_BYTES
    {
        return Err(INVALID.into());
    }
    Ok(Some(DesktopShortcut {
        filename: filename.into(),
        contents: contents.to_vec(),
    }))
}

pub(super) fn encode(application: &str, desktop: Option<&DesktopShortcut>) -> Vec<u8> {
    let mut bytes = application.as_bytes().to_vec();
    if let Some(desktop) = desktop {
        bytes.push(b'\n');
        bytes.extend_from_slice(desktop.filename.as_bytes());
        bytes.push(b'\n');
        bytes.extend_from_slice(&desktop.contents);
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_receipts_still_verify_without_claiming_a_shortcut() {
        assert_eq!(
            decode(
                b"com.example.teacher-desktop",
                "com.example.teacher-desktop"
            ),
            Ok(None)
        );
        assert!(decode(b"com.example.foreign", "com.example.teacher-desktop").is_err());
    }

    #[test]
    fn tracks_exact_shortcut_bytes_and_rejects_non_desktop_paths() {
        let desktop = DesktopShortcut {
            filename: "Рабочий стол FFCrate (2).lnk".into(),
            contents: vec![0x4c, 0, 0, b'\n', 0x01],
        };
        assert_eq!(
            decode(
                &encode("com.example.app", Some(&desktop)),
                "com.example.app"
            ),
            Ok(Some(desktop))
        );
        for path in [
            "..\\foreign.lnk",
            "../foreign.lnk",
            "C:\\foreign.lnk",
            ".lnk",
        ] {
            let receipt = format!("com.example.app\n{path}\nshell-link");
            assert!(decode(receipt.as_bytes(), "com.example.app").is_err());
        }
    }
}
