use super::{Error, Migration, Param, Path, Rows, Value};
use std::{
    ffi::{CStr, CString, c_char, c_void},
    ptr::{NonNull, null_mut},
    slice,
    time::Duration,
};

const ROW: i32 = 100;
const DONE: i32 = 101;

#[repr(C)]
struct Db {
    _opaque: [u8; 0],
}

#[repr(C)]
struct Stmt {
    _opaque: [u8; 0],
}

#[cfg_attr(windows, link(name = "winsqlite3", kind = "raw-dylib"))]
#[cfg_attr(not(windows), link(name = "sqlite3"))]
unsafe extern "C" {
    fn sqlite3_open_v2(
        name: *const c_char,
        db: *mut *mut Db,
        flags: i32,
        vfs: *const c_char,
    ) -> i32;
    fn sqlite3_close(db: *mut Db) -> i32;
    fn sqlite3_errmsg(db: *mut Db) -> *const c_char;
    fn sqlite3_extended_errcode(db: *mut Db) -> i32;
    fn sqlite3_busy_timeout(db: *mut Db, milliseconds: i32) -> i32;
    fn sqlite3_prepare_v2(
        db: *mut Db,
        sql: *const c_char,
        bytes: i32,
        stmt: *mut *mut Stmt,
        tail: *mut *const c_char,
    ) -> i32;
    fn sqlite3_finalize(stmt: *mut Stmt) -> i32;
    fn sqlite3_step(stmt: *mut Stmt) -> i32;
    fn sqlite3_bind_parameter_count(stmt: *mut Stmt) -> i32;
    fn sqlite3_bind_int64(stmt: *mut Stmt, index: i32, value: i64) -> i32;
    fn sqlite3_bind_double(stmt: *mut Stmt, index: i32, value: f64) -> i32;
    fn sqlite3_bind_null(stmt: *mut Stmt, index: i32) -> i32;
    fn sqlite3_bind_text(
        stmt: *mut Stmt,
        index: i32,
        value: *const c_char,
        size: i32,
        destroy: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> i32;
    fn sqlite3_bind_blob(
        stmt: *mut Stmt,
        index: i32,
        value: *const c_void,
        size: i32,
        destroy: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> i32;
    fn sqlite3_column_count(stmt: *mut Stmt) -> i32;
    fn sqlite3_column_name(stmt: *mut Stmt, index: i32) -> *const c_char;
    fn sqlite3_column_type(stmt: *mut Stmt, index: i32) -> i32;
    fn sqlite3_column_int64(stmt: *mut Stmt, index: i32) -> i64;
    fn sqlite3_column_double(stmt: *mut Stmt, index: i32) -> f64;
    fn sqlite3_column_text(stmt: *mut Stmt, index: i32) -> *const u8;
    fn sqlite3_column_blob(stmt: *mut Stmt, index: i32) -> *const c_void;
    fn sqlite3_column_bytes(stmt: *mut Stmt, index: i32) -> i32;
    fn sqlite3_changes(db: *mut Db) -> i32;
    fn sqlite3_last_insert_rowid(db: *mut Db) -> i64;
    fn sqlite3_exec(
        db: *mut Db,
        sql: *const c_char,
        callback: *const c_void,
        data: *mut c_void,
        message: *mut *mut c_char,
    ) -> i32;
}

pub struct Connection(NonNull<Db>);

impl Connection {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref();
        #[cfg(unix)]
        let bytes = {
            use std::os::unix::ffi::OsStrExt;
            path.as_os_str().as_bytes()
        };
        #[cfg(not(unix))]
        let bytes = path
            .to_str()
            .ok_or_else(|| Error::input("invalid database path"))?
            .as_bytes();
        let name = CString::new(bytes).map_err(|_| Error::input("database path contains NUL"))?;
        let mut db = null_mut();
        let code =
            unsafe { sqlite3_open_v2(name.as_ptr(), &mut db, 2 | 4 | 0x10000, std::ptr::null()) };
        let Some(db) = NonNull::new(db) else {
            return Err(Error {
                code: Some(code),
                message: "could not allocate SQLite connection".into(),
            });
        };
        let mut connection = Self(db);
        connection.check(code)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.script("PRAGMA foreign_keys = ON;")?;
        Ok(connection)
    }

    pub fn memory() -> Result<Self, Error> {
        Self::open(":memory:")
    }

    pub fn busy_timeout(&mut self, timeout: Duration) -> Result<(), Error> {
        let ms = timeout.as_millis().min(i32::MAX as u128) as i32;
        self.check(unsafe { sqlite3_busy_timeout(self.0.as_ptr(), ms) })
    }

    pub fn last_insert_rowid(&self) -> i64 {
        unsafe { sqlite3_last_insert_rowid(self.0.as_ptr()) }
    }

    /// Execute one statement with bound arguments. Statements that return rows use query.
    pub fn execute(&mut self, sql: &str, parameters: &[Param<'_>]) -> Result<u64, Error> {
        let statement = self.prepare(sql)?;
        self.bind(&statement, parameters)?;
        if unsafe { sqlite3_column_count(statement.0.as_ptr()) } != 0 {
            return Err(Error::input("statement returns rows, use query"));
        }
        if unsafe { sqlite3_step(statement.0.as_ptr()) } != DONE {
            return Err(self.error());
        }
        Ok(unsafe { sqlite3_changes(self.0.as_ptr()) }.max(0) as u64)
    }

    pub fn query(&mut self, sql: &str, parameters: &[Param<'_>]) -> Result<Rows, Error> {
        let mut rows = Vec::new();
        let columns = self.query_each(sql, parameters, |row| {
            rows.push(row);
            Ok(())
        })?;
        Ok(Rows { columns, rows })
    }

    /// Stream result rows without retaining the complete result in the driver.
    pub fn query_each(
        &mut self,
        sql: &str,
        parameters: &[Param<'_>],
        mut on_row: impl FnMut(Vec<Value>) -> Result<(), Error>,
    ) -> Result<Vec<String>, Error> {
        let statement = self.prepare(sql)?;
        self.bind(&statement, parameters)?;
        let pointer = statement.0.as_ptr();
        let count = unsafe { sqlite3_column_count(pointer) };
        let columns = (0..count)
            .map(|index| {
                let value = unsafe { sqlite3_column_name(pointer, index) };
                if value.is_null() {
                    Err(self.error())
                } else {
                    Ok(unsafe { CStr::from_ptr(value) }
                        .to_string_lossy()
                        .into_owned())
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        loop {
            match unsafe { sqlite3_step(pointer) } {
                DONE => return Ok(columns),
                ROW => {
                    let row = (0..count)
                        .map(|index| self.value(pointer, index))
                        .collect::<Result<Vec<_>, _>>()?;
                    on_row(row)?;
                }
                _ => return Err(self.error()),
            }
        }
    }

    /// Run a trusted schema or setup script. Use bound parameters for data.
    pub fn script(&mut self, sql: &str) -> Result<(), Error> {
        let text = sql_text(sql)?;
        let code = unsafe {
            sqlite3_exec(
                self.0.as_ptr(),
                text.as_ptr(),
                std::ptr::null(),
                null_mut(),
                null_mut(),
            )
        };
        self.check(code)
    }

    pub fn transaction<T>(
        &mut self,
        operation: impl FnOnce(&mut Connection) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.script("BEGIN IMMEDIATE")?;
        let mut transaction = Transaction {
            connection: self,
            committed: false,
        };
        let result = operation(transaction.connection)?;
        transaction.connection.script("COMMIT")?;
        transaction.committed = true;
        Ok(result)
    }

    /// Run ordered migrations and update SQLite's user_version in the same transaction.
    pub fn migrate(&mut self, migrations: &[Migration<'_>]) -> Result<u32, Error> {
        if migrations
            .first()
            .is_some_and(|migration| migration.version == 0)
            || migrations
                .iter()
                .any(|migration| migration.version > i32::MAX as u32)
            || migrations
                .windows(2)
                .any(|pair| pair[0].version >= pair[1].version)
        {
            return Err(Error::input(
                "migration versions must increase and fit in user_version",
            ));
        }
        self.transaction(|db| {
            let current = db.query("PRAGMA user_version", &[])?;
            let mut version = match current.get(0, "user_version") {
                Some(Value::Integer(value)) if *value >= 0 => *value as u32,
                _ => return Err(Error::input("invalid schema version")),
            };
            if migrations
                .last()
                .is_some_and(|migration| version > migration.version)
            {
                return Err(Error::input("database requires a newer app version"));
            }
            for migration in migrations {
                if migration.version > version {
                    db.script(migration.sql)?;
                    db.script(&format!("PRAGMA user_version = {}", migration.version))?;
                    version = migration.version;
                }
            }
            Ok(version)
        })
    }

    fn check(&self, code: i32) -> Result<(), Error> {
        if code == 0 { Ok(()) } else { Err(self.error()) }
    }

    fn error(&self) -> Error {
        let pointer = self.0.as_ptr();
        let message = unsafe { CStr::from_ptr(sqlite3_errmsg(pointer)) }
            .to_string_lossy()
            .into_owned();
        Error {
            code: Some(unsafe { sqlite3_extended_errcode(pointer) }),
            message,
        }
    }

    fn prepare(&self, sql: &str) -> Result<Statement, Error> {
        let sql = sql_text(sql)?;
        let mut statement = null_mut();
        let mut tail = std::ptr::null();
        self.check(unsafe {
            sqlite3_prepare_v2(self.0.as_ptr(), sql.as_ptr(), -1, &mut statement, &mut tail)
        })?;
        let statement =
            Statement(NonNull::new(statement).ok_or_else(|| Error::input("no SQL statement"))?);
        if !tail.is_null()
            && !unsafe { CStr::from_ptr(tail) }
                .to_bytes()
                .iter()
                .all(u8::is_ascii_whitespace)
        {
            return Err(Error::input("expected one SQL statement"));
        }
        Ok(statement)
    }

    fn bind(&self, statement: &Statement, values: &[Param<'_>]) -> Result<(), Error> {
        let stmt = statement.0.as_ptr();
        if values.len() != unsafe { sqlite3_bind_parameter_count(stmt) } as usize {
            return Err(Error::input("wrong number of bound parameters"));
        }
        for (index, value) in (1..).zip(values) {
            // All borrowed buffers remain alive until this statement is finalized.
            let code = unsafe {
                match value {
                    Param::Null => sqlite3_bind_null(stmt, index),
                    Param::Integer(value) => sqlite3_bind_int64(stmt, index, *value),
                    Param::Real(value) => sqlite3_bind_double(stmt, index, *value),
                    Param::Text(value) => sqlite3_bind_text(
                        stmt,
                        index,
                        value.as_ptr().cast(),
                        sql_len(value.len())?,
                        None,
                    ),
                    Param::Blob(value) => sqlite3_bind_blob(
                        stmt,
                        index,
                        value.as_ptr().cast(),
                        sql_len(value.len())?,
                        None,
                    ),
                }
            };
            self.check(code)?;
        }
        Ok(())
    }

    fn value(&self, stmt: *mut Stmt, index: i32) -> Result<Value, Error> {
        match unsafe { sqlite3_column_type(stmt, index) } {
            1 => Ok(Value::Integer(unsafe { sqlite3_column_int64(stmt, index) })),
            2 => Ok(Value::Real(unsafe { sqlite3_column_double(stmt, index) })),
            3 => {
                let data = unsafe { sqlite3_column_text(stmt, index) };
                let bytes = self.column_bytes(stmt, index, data)?;
                String::from_utf8(bytes)
                    .map(Value::Text)
                    .map_err(|_| Error::input("text result is not UTF-8"))
            }
            4 => {
                let data = unsafe { sqlite3_column_blob(stmt, index) }.cast();
                self.column_bytes(stmt, index, data).map(Value::Blob)
            }
            _ => Ok(Value::Null),
        }
    }

    fn column_bytes(&self, stmt: *mut Stmt, index: i32, data: *const u8) -> Result<Vec<u8>, Error> {
        let size = unsafe { sqlite3_column_bytes(stmt, index) };
        if size == 0 {
            return Ok(Vec::new());
        }
        if size < 0 || data.is_null() {
            return Err(self.error());
        }
        Ok(unsafe { slice::from_raw_parts(data, size as usize) }.to_vec())
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        unsafe { sqlite3_close(self.0.as_ptr()) };
    }
}

struct Statement(NonNull<Stmt>);

impl Drop for Statement {
    fn drop(&mut self) {
        unsafe { sqlite3_finalize(self.0.as_ptr()) };
    }
}

struct Transaction<'a> {
    connection: &'a mut Connection,
    committed: bool,
}

impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        if !self.committed {
            let _ = self.connection.script("ROLLBACK");
        }
    }
}

fn sql_text(sql: &str) -> Result<CString, Error> {
    CString::new(sql).map_err(|_| Error::input("SQL contains NUL"))
}

fn sql_len(size: usize) -> Result<i32, Error> {
    i32::try_from(size).map_err(|_| Error::input("parameter is too large"))
}
