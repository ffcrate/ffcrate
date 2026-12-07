use std::{fs, io, path::Path};

const COVERS: [(&str, &[u8]); 3] = [
    ("relay.jpg", include_bytes!("../assets/relay.jpg")),
    ("glass.jpg", include_bytes!("../assets/glass.jpg")),
    ("blue.jpg", include_bytes!("../assets/blue.jpg")),
];

pub fn write_covers(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    for (name, data) in COVERS {
        fs::write(path.join(name), data)?;
    }
    Ok(())
}

#[cfg(feature = "desktop")]
pub use local::LocalAssets;

#[cfg(feature = "desktop")]
mod local {
    use super::*;
    use std::{
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    const TRACKS: [(&str, &[u8]); 3] = [
        ("relay.wav", include_bytes!("../assets/relay.wav")),
        ("glass.wav", include_bytes!("../assets/glass.wav")),
        ("blue.wav", include_bytes!("../assets/blue.wav")),
    ];

    pub struct LocalAssets(PathBuf);

    impl LocalAssets {
        pub fn new() -> io::Result<Self> {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(io::Error::other)?;
            let path = std::env::temp_dir().join(format!(
                "night-signal-{}-{}",
                std::process::id(),
                stamp.as_nanos()
            ));
            fs::create_dir(&path)?;
            let assets = Self(path);
            write_covers(&assets.0)?;
            for (name, data) in TRACKS {
                fs::write(assets.0.join(name), data)?;
            }
            Ok(assets)
        }

        pub fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for LocalAssets {
        fn drop(&mut self) {
            for (name, _) in COVERS.into_iter().chain(TRACKS) {
                let _ = fs::remove_file(self.0.join(name));
            }
            let _ = fs::remove_dir(&self.0);
        }
    }
}
