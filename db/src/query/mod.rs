//! Build SQLite queries as Rust values and execute them on a [`Connection`](crate::Connection).
//!
//! Declare the table and columns you need, then compose and reuse filters and selections.
//! `select` determines the Rust result type. SQLite checks the actual schema on execution.
//!
//! ```
//! use ffcrate_db::{Connection, Error, Migration, query::{Column, Query, Table}};
//!
//! const ORDERS: Table = Table::new("orders");
//! const ID: Column<i64> = ORDERS.column("id");
//! const TITLE: Column<String> = ORDERS.column("title");
//! const TOTAL: Column<i64> = ORDERS.column("total_cents");
//! const STATUS: Column<String> = ORDERS.column("status");
//!
//! fn open_orders(minimum: Option<i64>) -> Query<(i64, String)> {
//!     ORDERS.query()
//!         .filter(STATUS.eq("open"))
//!         .filter_if(minimum.map(|cents| TOTAL.ge(cents)))
//!         .order_by(TOTAL.desc())
//!         .order_by(ID.asc())
//!         .limit(20)
//!         .select((ID, TITLE))
//! }
//!
//! # fn main() -> Result<(), Error> {
//! let mut db = Connection::memory()?;
//! db.migrate(&[Migration {
//!     version: 1,
//!     sql: "CREATE TABLE orders (id INTEGER PRIMARY KEY, title TEXT NOT NULL,
//!                             total_cents INTEGER NOT NULL, status TEXT NOT NULL);",
//! }])?;
//! let insert = ORDERS.insert([ID.set(1), TITLE.set("Sample"), TOTAL.set(1200), STATUS.set("open")]);
//! let list = open_orders(Some(1000));
//! let rows = db.transaction(|db| {
//!     db.apply(&insert)?;
//!     db.fetch(&list)
//! })?;
//! assert_eq!(rows, vec![(1, String::from("Sample"))]);
//! # Ok(())
//! # }
//! ```
//!
//! The DSL checks that expressions use compatible Rust types.
//!
//! ```compile_fail
//! use ffcrate_db::query::Table;
//! let id = Table::new("orders").column::<i64>("id");
//! let predicate = id.eq("wrong type");
//! ```

mod expression;
mod mutation;
mod projection;

use std::vec::IntoIter;

use crate::{Error, Param, Value};
use expression::Node;
use projection::Item;

pub use expression::{Column, Expr, Order, SqlValue, count_all};
pub use mutation::{Assignment, Command};
pub use projection::Projection;

/// A SQLite table name and its optional alias.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Table {
    name: &'static str,
    alias: Option<&'static str>,
}

impl Table {
    /// Name a table in the current database. The whole name is quoted as one identifier.
    pub const fn new(name: &'static str) -> Self {
        Self { name, alias: None }
    }

    /// Use a separate SQL name for reads, for example in a self join.
    pub const fn alias(self, alias: &'static str) -> Self {
        Self {
            alias: Some(alias),
            ..self
        }
    }

    /// Declare a column's Rust value type. Use `Option<T>` for nullable values.
    pub const fn column<T: SqlValue>(self, name: &'static str) -> Column<T> {
        Column::new(self, name)
    }

    pub fn query(self) -> Query {
        Source::from(self).query()
    }

    fn qualifier(self) -> &'static str {
        self.alias.unwrap_or(self.name)
    }

    fn write(&self, out: &mut Statement<'_>) {
        out.identifier(self.name);
        if let Some(alias) = self.alias {
            out.alias(alias);
        }
    }
}

/// A table or a named subquery to use in `FROM` or a join.
#[derive(Clone, Debug)]
pub struct Source {
    table: Table,
    subquery: Option<Box<Select>>,
}

impl From<Table> for Source {
    fn from(table: Table) -> Self {
        Self {
            table,
            subquery: None,
        }
    }
}

impl Source {
    /// Reference a column exposed by this source. For computed subquery columns, use a projection alias.
    pub fn column<T: SqlValue>(&self, name: &'static str) -> Column<T> {
        self.table.column(name)
    }

    /// Start a new `SELECT` with this source.
    pub fn query(self) -> Query {
        Query {
            select: Select {
                source: self,
                columns: Vec::new(),
                joins: Vec::new(),
                filters: Vec::new(),
                group: Vec::new(),
                having: Vec::new(),
                order: Vec::new(),
                distinct: false,
                limit: None,
                offset: None,
            },
            decode: |values| Ok(values.collect()),
        }
    }

    fn write<'a>(&'a self, out: &mut Statement<'a>) {
        if let Some(select) = &self.subquery {
            out.sql.push('(');
            select.write(out);
            out.sql.push(')');
            out.alias(self.table.name);
        } else {
            self.table.write(out);
        }
    }
}

/// A deferred `SELECT` with a Rust result type for each row.
///
/// These methods compose clauses in one `SELECT`. Use [`Query::subquery`] to filter or
/// join the result of a completed query, for example after applying its limit.
#[derive(Debug)]
#[must_use]
pub struct Query<T = Vec<Value>> {
    select: Select,
    decode: fn(&mut IntoIter<Value>) -> Result<T, Error>,
}

impl<T> Clone for Query<T> {
    fn clone(&self) -> Self {
        Self {
            select: self.select.clone(),
            decode: self.decode,
        }
    }
}

#[derive(Clone, Debug)]
struct Select {
    source: Source,
    columns: Vec<Item>,
    joins: Vec<Join>,
    filters: Vec<Expr<bool>>,
    group: Vec<Node>,
    having: Vec<Expr<bool>>,
    order: Vec<Order>,
    distinct: bool,
    limit: Option<u32>,
    offset: Option<u32>,
}

#[derive(Clone, Debug)]
struct Join {
    kind: &'static str,
    source: Source,
    on: Expr<bool>,
}

impl<T> Query<T> {
    /// Add a `WHERE` predicate. Repeated filters are combined with `AND`.
    pub fn filter(mut self, predicate: Expr<bool>) -> Self {
        self.select.filters.push(predicate);
        self
    }

    /// Add a predicate when the caller supplied one.
    pub fn filter_if(self, predicate: Option<Expr<bool>>) -> Self {
        match predicate {
            Some(predicate) => self.filter(predicate),
            None => self,
        }
    }

    /// Set the projection. A column yields a scalar and a tuple of columns yields a tuple.
    pub fn select<P: Projection>(mut self, projection: P) -> Query<P::Output> {
        self.select.columns.clear();
        projection.append(&mut self.select.columns);
        Query {
            select: self.select,
            decode: P::decode,
        }
    }

    pub fn distinct(mut self) -> Self {
        self.select.distinct = true;
        self
    }

    pub fn inner_join(self, source: impl Into<Source>, on: Expr<bool>) -> Self {
        self.join(" INNER JOIN ", source.into(), on)
    }

    /// Keep unmatched rows from the left. Project right-hand columns as nullable values.
    pub fn left_join(self, source: impl Into<Source>, on: Expr<bool>) -> Self {
        self.join(" LEFT JOIN ", source.into(), on)
    }

    fn join(mut self, kind: &'static str, source: Source, on: Expr<bool>) -> Self {
        self.select.joins.push(Join { kind, source, on });
        self
    }

    /// Add a group key. Call again for additional keys.
    pub fn group_by<K>(mut self, key: impl Into<Expr<K>>) -> Self {
        self.select.group.push(key.into().node);
        self
    }

    /// Filter groups created with `group_by`. Repeated predicates are combined with `AND`.
    pub fn having(mut self, predicate: Expr<bool>) -> Self {
        self.select.having.push(predicate);
        self
    }

    /// Append a sort key in priority order.
    pub fn order_by(mut self, order: Order) -> Self {
        self.select.order.push(order);
        self
    }

    /// Set the maximum number of rows for the current `SELECT`.
    pub fn limit(mut self, limit: u32) -> Self {
        self.select.limit = Some(limit);
        self
    }

    /// Set the number of ordered rows to skip in the current `SELECT`.
    pub fn offset(mut self, offset: u32) -> Self {
        self.select.offset = Some(offset);
        self
    }

    /// Use this query as a named source in another `SELECT`.
    pub fn subquery(self, alias: &'static str) -> Source {
        Source {
            table: Table::new(alias),
            subquery: Some(Box::new(self.select)),
        }
    }

    /// Use this query as an `EXISTS` predicate in another query.
    pub fn exists(self) -> Expr<bool> {
        Expr::new(Node::Exists(Box::new(self.select)))
    }

    /// Render SQL and its ordered bind parameters without opening a connection.
    pub fn compile(&self) -> Statement<'_> {
        let mut out = Statement::default();
        self.select.write(&mut out);
        out
    }
}

impl Select {
    fn write<'a>(&'a self, out: &mut Statement<'a>) {
        out.sql.push_str(if self.distinct {
            "SELECT DISTINCT "
        } else {
            "SELECT "
        });
        if self.columns.is_empty() {
            out.sql.push('*');
        } else {
            out.separated(&self.columns, ", ", Item::write);
        }
        out.sql.push_str(" FROM ");
        self.source.write(out);
        for join in &self.joins {
            out.sql.push_str(join.kind);
            join.source.write(out);
            out.sql.push_str(" ON ");
            join.on.node.write(out);
        }
        write_predicates(out, " WHERE ", &self.filters);
        if !self.group.is_empty() {
            out.sql.push_str(" GROUP BY ");
            out.separated(&self.group, ", ", |out, node| node.write(out));
        }
        write_predicates(out, " HAVING ", &self.having);
        if !self.order.is_empty() {
            out.sql.push_str(" ORDER BY ");
            out.separated(&self.order, ", ", |out, order| order.write(out));
        }
        if let Some(limit) = self.limit {
            out.sql.push_str(" LIMIT ");
            out.bind(Param::Integer(limit.into()));
        } else if self.offset.is_some() {
            out.sql.push_str(" LIMIT -1");
        }
        if let Some(offset) = self.offset {
            out.sql.push_str(" OFFSET ");
            out.bind(Param::Integer(offset.into()));
        }
    }
}

fn write_predicates<'a>(out: &mut Statement<'a>, clause: &str, predicates: &'a [Expr<bool>]) {
    if !predicates.is_empty() {
        out.sql.push_str(clause);
        out.separated(predicates, " AND ", |out, predicate| {
            predicate.node.write(out)
        });
    }
}

/// The SQL and arguments in the order expected by the native driver.
#[derive(Debug, Default, PartialEq)]
pub struct Statement<'a> {
    pub sql: String,
    pub params: Vec<Param<'a>>,
}

impl<'a> Statement<'a> {
    fn bind(&mut self, param: Param<'a>) {
        self.sql.push('?');
        self.params.push(param);
    }

    fn identifier(&mut self, name: &str) {
        self.sql.push('"');
        for character in name.chars() {
            self.sql.push(character);
            if character == '"' {
                self.sql.push('"');
            }
        }
        self.sql.push('"');
    }

    fn alias(&mut self, name: &str) {
        self.sql.push_str(" AS ");
        self.identifier(name);
    }

    fn separated<I: IntoIterator>(
        &mut self,
        items: I,
        separator: &str,
        mut write: impl FnMut(&mut Self, I::Item),
    ) {
        for (index, item) in items.into_iter().enumerate() {
            if index > 0 {
                self.sql.push_str(separator);
            }
            write(self, item);
        }
    }
}

#[cfg(any(
    windows,
    target_os = "linux",
    target_vendor = "apple",
    target_os = "android"
))]
impl crate::Connection {
    /// Execute a query and decode each row into its selected Rust type.
    pub fn fetch<T>(&mut self, query: &Query<T>) -> Result<Vec<T>, Error> {
        let statement = query.compile();
        let mut rows = Vec::new();
        self.query_each(&statement.sql, &statement.params, |values| {
            rows.push((query.decode)(&mut values.into_iter())?);
            Ok(())
        })?;
        Ok(rows)
    }

    /// Execute a write and return the number of changed rows.
    pub fn apply(&mut self, command: &Command) -> Result<u64, Error> {
        let statement = command.compile()?;
        self.execute(&statement.sql, &statement.params)
    }
}
