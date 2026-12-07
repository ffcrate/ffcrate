#![cfg(any(windows, target_os = "linux", target_os = "macos"))]

use ffcrate_db::{Connection, Migration, Param, Value};

#[test]
fn bound_values_and_failed_transactions_survive_migration() {
    let mut db = Connection::memory().unwrap();
    let migrations = [Migration {
        version: 1,
        sql: "CREATE TABLE job (id INTEGER PRIMARY KEY, name TEXT UNIQUE, photo BLOB);",
    }];
    assert_eq!(db.migrate(&migrations).unwrap(), 1);
    assert_eq!(db.migrate(&migrations).unwrap(), 1);
    let input = "Café'; DROP TABLE job; --";
    db.execute(
        "INSERT INTO job VALUES (?, ?, ?)",
        &[Param::Integer(1), Param::Text(input), Param::Blob(&[])],
    )
    .unwrap();
    assert_eq!(db.last_insert_rowid(), 1);
    let result = db.transaction(|db| {
        db.execute(
            "INSERT INTO job VALUES (?, ?, NULL)",
            &[Param::Integer(2), Param::Text("temporary")],
        )?;
        db.execute(
            "INSERT INTO job VALUES (?, ?, NULL)",
            &[Param::Integer(3), Param::Text(input)],
        )?;
        Ok(())
    });
    assert!(result.is_err());
    let rows = db
        .query("SELECT name, photo FROM job ORDER BY id", &[])
        .unwrap();
    assert_eq!(rows.rows.len(), 1);
    assert_eq!(rows.get(0, "name"), Some(&Value::Text(input.to_owned())));
    assert_eq!(rows.get(0, "photo"), Some(&Value::Blob(Vec::new())));
}
