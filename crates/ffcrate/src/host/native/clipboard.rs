use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Default)]
pub(super) struct ClipboardAssets {
    directory: Option<PathBuf>,
    next: u64,
}

impl ClipboardAssets {
    pub(super) fn store(&mut self, bytes: &[u8], format: u32) -> Option<String> {
        let extension = match format {
            1 => "png",
            2 => "tiff",
            3 => "bmp",
            4 => "jpg",
            _ => return None,
        };
        if bytes.is_empty() || bytes.len() > 64 * 1024 * 1024 {
            return None;
        }
        if self.directory.is_none() {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_nanos();
            #[cfg(any(target_os = "ios", target_os = "android"))]
            let temp = super::native::cache_dir();
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            let temp = std::env::temp_dir();
            let path = temp.join(format!("ffcrate-{}-{stamp}", std::process::id()));
            let directory = fs::DirBuilder::new();
            #[cfg(unix)]
            let directory = {
                use std::os::unix::fs::DirBuilderExt;
                let mut directory = directory;
                directory.mode(0o700);
                directory
            };
            directory.create(&path).ok()?;
            self.directory = Some(path);
        }
        self.next += 1;
        let path = self
            .directory
            .as_ref()?
            .join(format!("clipboard-{}.{extension}", self.next));
        fs::write(&path, bytes).ok()?;
        Some(path.to_string_lossy().into_owned())
    }
}

impl Drop for ClipboardAssets {
    fn drop(&mut self) {
        if let Some(directory) = self.directory.take() {
            let _ = fs::remove_dir_all(directory);
        }
    }
}
