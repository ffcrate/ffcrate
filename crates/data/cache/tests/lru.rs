use ffcrate_cache::{Admission, Cache, Config, GroupConfig, Limits};
use std::{fs, path::PathBuf, time::SystemTime};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let index = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ffcrate-cache-test-{}-{stamp}-{index}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn access_order_is_persistent_and_group_cleanup_is_scoped() {
    let directory = Scratch::new();
    let other = directory.0.join("separate-path");
    let config = Config::new(&directory.0)
        .max_total_bytes(12)
        .group(GroupConfig::new(
            "images",
            Limits {
                max_item_bytes: Some(4),
                max_total_bytes: Some(8),
            },
        ))
        .group(GroupConfig::new("documents", Limits::default()).directory(&other));
    let disk = Cache::open(config.clone()).unwrap();
    disk.put("images", "first", &b"abcd"[..]).unwrap();
    disk.put("images", "second", &b"efgh"[..]).unwrap();
    disk.put("documents", "one", &b"1234"[..]).unwrap();
    assert!(disk.access("images", "first").unwrap().is_some());
    drop(disk);
    let disk = Cache::open(config).unwrap();
    disk.put("images", "third", &b"ijkl"[..]).unwrap();
    assert!(disk.access("images", "second").unwrap().is_none());
    assert!(disk.access("images", "first").unwrap().is_some());
    assert_eq!(
        disk.put("images", "first", &b"over budget"[..]).unwrap(),
        Admission::TooLarge
    );
    assert_eq!(disk.total_bytes().unwrap(), 12);
    assert_eq!(disk.clear("images").unwrap(), 8);
    let groups = disk.stats().unwrap();
    assert_eq!(groups[0].name, "documents");
    assert!(
        groups[0]
            .directory
            .starts_with(other.canonicalize().unwrap())
    );
    assert_eq!(groups[0].bytes, 4);
    assert_eq!(groups[1].files, 0);
}

#[test]
fn global_limit_uses_last_access_across_groups() {
    let directory = Scratch::new();
    let disk = Cache::open(
        Config::new(&directory.0)
            .max_total_bytes(6)
            .group(GroupConfig::new("images", Limits::default()))
            .group(GroupConfig::new("files", Limits::default())),
    )
    .unwrap();
    disk.put("images", "original", &b"abc"[..]).unwrap();
    disk.put("files", "copy", &b"abc"[..]).unwrap();
    disk.access("images", "original").unwrap();
    disk.put("files", "recent", &b"abc"[..]).unwrap();
    assert!(disk.get("files", "copy").unwrap().is_none());
    assert_eq!(disk.total_bytes().unwrap(), 6);
}

#[test]
fn committed_removal_invalidates_even_if_metadata_cleanup_fails() {
    let directory = Scratch::new();
    let disk =
        Cache::open(Config::new(&directory.0).group(GroupConfig::new("files", Limits::default())))
            .unwrap();
    let Admission::Stored(entry) = disk.put("files", "one", &b"data"[..]).unwrap() else {
        panic!("entry should fit");
    };
    let metadata = entry.path.with_file_name("key");
    fs::remove_file(&metadata).unwrap();
    fs::create_dir(&metadata).unwrap();
    let before = disk.invalidation();
    assert!(disk.remove("files", "one").is_err());
    assert!(disk.access("files", "one").unwrap().is_none());
    assert_ne!(disk.invalidation(), before);
}
