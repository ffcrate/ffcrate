use ffcrate_android_bridge as bridge;
use std::{marker::PhantomData, rc::Rc, time::Duration};

use super::{Error, Migration, Param, Path, Rows, Value, statements::split};

pub struct Connection {
    handle: i64,
    last_row: i64,
    // SQLiteDatabase assigns a transaction to the Java thread that opened it.
    thread: PhantomData<Rc<()>>,
}

impl Connection {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path
            .as_ref()
            .to_str()
            .ok_or_else(|| Error::input("invalid database path"))?;
        if path.contains('\0') {
            return Err(Error::input("database path contains NUL"));
        }
        let mut request = bridge::request(0);
        bridge::string(&mut request, path);
        let response = call(&request)?;
        let mut connection = Self {
            handle: reader(&response).i64().map_err(Error::input)?,
            last_row: 0,
            thread: PhantomData,
        };
        connection.busy_timeout(Duration::from_secs(5))?;
        Ok(connection)
    }

    pub fn memory() -> Result<Self, Error> {
        Self::open(":memory:")
    }

    pub fn busy_timeout(&mut self, timeout: Duration) -> Result<(), Error> {
        let mut request = handle(1, self.handle);
        request
            .extend_from_slice(&(timeout.as_millis().min(i32::MAX as u128) as u32).to_be_bytes());
        call(&request).map(|_| ())
    }

    pub fn last_insert_rowid(&self) -> i64 {
        self.last_row
    }

    pub fn execute(&mut self, sql: &str, parameters: &[Param<'_>]) -> Result<u64, Error> {
        let response = statement(2, self.handle, sql, parameters)?;
        let mut response = reader(&response);
        let changed = response.i64().map_err(Error::input)?;
        self.last_row = response.i64().map_err(Error::input)?;
        Ok(changed.max(0) as u64)
    }

    pub fn query(&mut self, sql: &str, parameters: &[Param<'_>]) -> Result<Rows, Error> {
        let mut rows = Vec::new();
        let columns = self.query_each(sql, parameters, |row| {
            rows.push(row);
            Ok(())
        })?;
        Ok(Rows { columns, rows })
    }

    pub fn query_each(
        &mut self,
        sql: &str,
        parameters: &[Param<'_>],
        mut on_row: impl FnMut(Vec<Value>) -> Result<(), Error>,
    ) -> Result<Vec<String>, Error> {
        let response = statement(3, self.handle, sql, parameters)?;
        let mut header = reader(&response);
        let cursor = Cursor(header.i64().map_err(Error::input)?);
        let count = header.u32().map_err(Error::input)?;
        let columns = (0..count)
            .map(|_| header.string().map_err(Error::input))
            .collect::<Result<Vec<_>, _>>()?;
        let next = handle(4, cursor.0);
        loop {
            let response = call(&next)?;
            let mut row = reader(&response);
            if row.flag().map_err(Error::input)? == 0 {
                return Ok(columns);
            }
            let values = (0..count)
                .map(|_| read_value(&mut row).map_err(Error::input))
                .collect::<Result<Vec<_>, _>>()?;
            on_row(values)?;
        }
    }

    pub fn script(&mut self, sql: &str) -> Result<(), Error> {
        for sql in split(sql)? {
            let mut request = handle(6, self.handle);
            bridge::string(&mut request, sql);
            call(&request)?;
        }
        Ok(())
    }

    pub fn transaction<T>(
        &mut self,
        operation: impl FnOnce(&mut Connection) -> Result<T, Error>,
    ) -> Result<T, Error> {
        call(&handle(7, self.handle))?;
        struct Rollback<'a>(&'a mut Connection, bool);
        impl Drop for Rollback<'_> {
            fn drop(&mut self) {
                if self.1 {
                    let _ = call(&handle(9, self.0.handle));
                }
            }
        }
        let mut transaction = Rollback(self, true);
        let result = operation(transaction.0)?;
        transaction.1 = false;
        call(&handle(8, transaction.0.handle))?;
        Ok(result)
    }

    pub fn migrate(&mut self, migrations: &[Migration<'_>]) -> Result<u32, Error> {
        if migrations.first().is_some_and(|entry| entry.version == 0)
            || migrations
                .iter()
                .any(|entry| entry.version > i32::MAX as u32)
            || migrations
                .windows(2)
                .any(|pair| pair[0].version >= pair[1].version)
        {
            return Err(Error::input(
                "migration versions must increase and fit in user_version",
            ));
        }
        self.transaction(|db| {
            let version = db.query("PRAGMA user_version", &[])?;
            let Some(Value::Integer(current @ 0..)) = version.get(0, "user_version") else {
                return Err(Error::input("invalid schema version"));
            };
            let mut current = *current as u32;
            if migrations.last().is_some_and(|last| last.version < current) {
                return Err(Error::input("database requires a newer app version"));
            }
            for entry in migrations {
                if entry.version <= current {
                    continue;
                }
                db.script(entry.sql)?;
                db.script(&format!("PRAGMA user_version = {}", entry.version))?;
                current = entry.version;
            }
            Ok(current)
        })
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let _ = call(&handle(10, self.handle));
    }
}

struct Cursor(i64);
impl Drop for Cursor {
    fn drop(&mut self) {
        let _ = call(&handle(5, self.0));
    }
}

fn call(request: &[u8]) -> Result<Vec<u8>, Error> {
    bridge::call(3, request).map_err(Error::input)
}

fn handle(operation: u8, handle: i64) -> Vec<u8> {
    let mut request = bridge::request(operation);
    request.extend_from_slice(&handle.to_be_bytes());
    request
}

fn reader(response: &[u8]) -> bridge::Reader<'_> {
    bridge::Reader::new(response)
}

fn statement(
    operation: u8,
    id: i64,
    sql: &str,
    parameters: &[Param<'_>],
) -> Result<Vec<u8>, Error> {
    let parts = split(sql)?;
    let [sql] = parts.as_slice() else {
        return Err(Error::input("expected one SQL statement"));
    };
    let mut request = handle(operation, id);
    bridge::string(&mut request, sql);
    request.extend_from_slice(&(parameters.len() as u32).to_be_bytes());
    for param in parameters {
        match param {
            Param::Null => request.push(0),
            Param::Integer(value) => {
                request.push(1);
                request.extend_from_slice(&value.to_be_bytes());
            }
            Param::Real(value) => {
                request.push(2);
                request.extend_from_slice(&value.to_bits().to_be_bytes());
            }
            Param::Text(value) => {
                request.push(3);
                bridge::string(&mut request, value);
            }
            Param::Blob(value) => {
                request.push(4);
                bridge::bytes(&mut request, value);
            }
        }
    }
    call(&request)
}

fn read_value(row: &mut bridge::Reader<'_>) -> Result<Value, String> {
    match row.flag()? {
        0 => Ok(Value::Null),
        1 => Ok(Value::Integer(row.i64()?)),
        2 => Ok(Value::Real(f64::from_bits(row.i64()? as u64))),
        3 => Ok(Value::Text(row.string()?)),
        4 => Ok(Value::Blob(row.bytes()?.to_vec())),
        _ => Err("unknown SQLite value type".into()),
    }
}
