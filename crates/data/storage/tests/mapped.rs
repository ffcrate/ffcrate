use ffcrate_storage::{Change, Edit, Store, Value};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::SystemTime,
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let index = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ffcrate-store-test-{}-{stamp}-{index}",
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
fn grows_reopens_and_compacts_with_one_writer_and_atomic_batches() {
    let directory = Scratch::new();
    let path = directory.0.join("settings");
    let mut store = Store::open(&path).unwrap();
    assert!(Store::open(&path).is_err());
    let changes = store.subscribe();
    store
        .apply([
            Edit::Set("line", Value::Text("Печать")),
            Edit::Set("enabled", Value::Bool(true)),
            Edit::Set("bytes", Value::Bytes(&[0, 1, 255])),
        ])
        .unwrap();
    assert_eq!(
        changes.recv().unwrap(),
        Change::Keys(vec!["line".into(), "enabled".into(), "bytes".into()])
    );
    for number in 0..2000 {
        store.set("revision", Value::Integer(number)).unwrap();
    }
    store.remove("enabled").unwrap();
    store.sync().unwrap();
    let original = fs::metadata(&path).unwrap().len();
    store.compact().unwrap();
    assert!(fs::metadata(&path).unwrap().len() < original);
    store.backup(directory.0.join("backup")).unwrap();
    drop(store);
    for file in [path, directory.0.join("backup")] {
        let store = Store::open(file).unwrap();
        assert_eq!(store.len(), 3);
        assert_eq!(store.get("line"), Some(Value::Text("Печать")));
        assert_eq!(store.get("revision"), Some(Value::Integer(1999)));
        assert_eq!(store.get("bytes"), Some(Value::Bytes(&[0, 1, 255])));
    }
}

#[test]
fn invalid_tail_drops_the_entire_last_batch() {
    let directory = Scratch::new();
    let path = directory.0.join("settings");
    let mut store = Store::open(&path).unwrap();
    store.set("line", Value::Text("stable")).unwrap();
    store
        .apply([
            Edit::Set("line", Value::Text("interrupted")),
            Edit::Set("added", Value::Float(10.5)),
        ])
        .unwrap();
    store.sync().unwrap();
    drop(store);
    let mut bytes = fs::read(&path).unwrap();
    let first = 8;
    let length = u32::from_le_bytes(bytes[first..first + 4].try_into().unwrap()) as usize;
    bytes[first + 8 + length + 4] ^= 0x80;
    fs::write(&path, bytes).unwrap();
    let mut store = Store::open(&path).unwrap();
    assert_eq!(store.get("line"), Some(Value::Text("stable")));
    assert_eq!(store.get("added"), None);
    store.set("added", Value::Float(42.0)).unwrap();
    drop(store);
    assert_eq!(
        Store::open(&path).unwrap().get("added"),
        Some(Value::Float(42.0))
    );
}
