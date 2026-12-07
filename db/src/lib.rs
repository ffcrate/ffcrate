//! Composable SQLite queries and transactions through the operating system SQLite library.
//!
//! Start with the [query DSL](query) for application reads and writes. Use [`Migration`]
//! for schema changes and [`Connection`] for SQL that uses SQLite-specific features.
use std::{fmt, path::Path};

pub mod query;
pub mod records;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Param<'a> {
    Null,
    Integer(i64),
    Real(f64),
    Text(&'a str),
    Blob(&'a [u8]),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rows {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

impl Rows {
    pub fn get(&self, row: usize, column: &str) -> Option<&Value> {
        let index = self.columns.iter().position(|name| name == column)?;
        self.rows.get(row)?.get(index)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error {
    pub code: Option<i32>,
    pub message: String,
}

impl Error {
    fn input(message: impl Into<String>) -> Self {
        Self {
            code: None,
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(code) = self.code {
            write!(formatter, "SQLite {code}: {}", self.message)
        } else {
            formatter.write_str(&self.message)
        }
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Copy, Debug)]
pub struct Migration<'a> {
    pub version: u32,
    pub sql: &'a str,
}

#[cfg(any(target_os = "windows", target_os = "linux", target_vendor = "apple"))]
mod sqlite;

#[cfg(any(target_os = "windows", target_os = "linux", target_vendor = "apple"))]
pub use sqlite::Connection;

#[cfg(target_os = "android")]
mod android;
#[cfg(any(target_os = "android", test))]
mod statements;
#[cfg(target_os = "android")]
pub use android::Connection;

#[cfg(not(any(
    target_os = "windows",
    target_os = "linux",
    target_vendor = "apple",
    target_os = "android"
)))]
pub struct Connection {
    _unavailable: (),
}

#[cfg(not(any(
    target_os = "windows",
    target_os = "linux",
    target_vendor = "apple",
    target_os = "android"
)))]
impl Connection {
    pub fn open(_: impl AsRef<Path>) -> Result<Self, Error> {
        Err(Error::input(
            "the SQLite system driver is unavailable on this target",
        ))
    }

    pub fn memory() -> Result<Self, Error> {
        Self::open(":memory:")
    }
}
