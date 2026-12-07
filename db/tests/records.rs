#![cfg(any(windows, target_vendor = "apple", target_os = "linux"))]

use ffcrate_db::records::{Query, Record, Store};

#[test]
fn committed_revisions_stable_cursors_and_cross_connection_search() {
    let path = std::env::temp_dir().join(format!("ffcrate-records-{}.sqlite3", std::process::id()));
    let record = |id: &str, order, text: &str| Record {
        id: id.into(),
        order,
        text: text.into(),
        payload: vec![0, 3, 255],
    };
    {
        let mut writer = Store::open(&path, "messages").unwrap();
        let mut reader = Store::open(&path, "messages").unwrap();
        assert_eq!(writer.put(&record("a", 9, "Отчёт про Paris")).unwrap(), 1);
        assert_eq!(writer.put(&record("a", 9, "Отчёт про Paris")).unwrap(), 1);
        assert_eq!(writer.put(&record("b", 9, "PARIS отправлен")).unwrap(), 2);
        assert_eq!(writer.put(&record("c", 2, "Отчёт выполнен")).unwrap(), 3);

        let query = Query {
            text: "PARIS".into(),
            limit: 1,
            after: None,
        };
        let first = reader.query(&query).unwrap();
        assert_eq!(first.revision, 3);
        assert_eq!(first.records[0].id, "b");
        let later = reader
            .query(&Query {
                after: first.next,
                ..query
            })
            .unwrap();
        assert_eq!(later.records[0].id, "a");
        assert!(later.next.is_none());
        assert_eq!(
            reader
                .query(&Query {
                    text: "ОТЧЁТ paris".into(),
                    ..Query::default()
                })
                .unwrap()
                .records
                .len(),
            1
        );
        assert_eq!(writer.remove("a").unwrap(), 4);
        assert_eq!(reader.revision().unwrap(), 4);
    }
    let mut restarted = Store::open(&path, "messages").unwrap();
    assert_eq!(restarted.query(&Query::default()).unwrap().records.len(), 2);
    drop(restarted);
    std::fs::remove_file(path).unwrap();
}
