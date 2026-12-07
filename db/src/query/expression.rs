use std::{marker::PhantomData, ops::Not};

use super::{Query, Select, Statement, Table};
use crate::{Error, Param, Value};

/// Converts between a Rust type and the SQLite value passed through the driver.
pub trait SqlValue: Sized {
    fn into_value(self) -> Value;
    fn from_value(value: Value) -> Result<Self, Error>;
}

macro_rules! sql_value {
    ($rust:ty, $variant:ident, $name:literal) => {
        impl SqlValue for $rust {
            fn into_value(self) -> Value {
                Value::$variant(self)
            }

            fn from_value(value: Value) -> Result<Self, Error> {
                match value {
                    Value::$variant(value) => Ok(value),
                    _ => Err(expected($name)),
                }
            }
        }
    };
}

sql_value!(i64, Integer, "an integer");
sql_value!(f64, Real, "a real");
sql_value!(String, Text, "text");
sql_value!(Vec<u8>, Blob, "a blob");

impl SqlValue for i32 {
    fn into_value(self) -> Value {
        Value::Integer(self.into())
    }

    fn from_value(value: Value) -> Result<Self, Error> {
        i64::from_value(value)?
            .try_into()
            .map_err(|_| expected("an integer that fits in i32"))
    }
}

impl SqlValue for bool {
    fn into_value(self) -> Value {
        Value::Integer(self.into())
    }

    fn from_value(value: Value) -> Result<Self, Error> {
        match value {
            Value::Integer(0) => Ok(false),
            Value::Integer(1) => Ok(true),
            _ => Err(expected("a boolean integer (0 or 1)")),
        }
    }
}

impl<T: SqlValue> SqlValue for Option<T> {
    fn into_value(self) -> Value {
        self.map_or(Value::Null, T::into_value)
    }

    fn from_value(value: Value) -> Result<Self, Error> {
        match value {
            Value::Null => Ok(None),
            value => T::from_value(value).map(Some),
        }
    }
}

fn expected(kind: &str) -> Error {
    Error::input(format!("expected {kind} in SQLite result"))
}

/// A qualified column with a declared Rust value type.
#[derive(Debug)]
pub struct Column<T> {
    pub(super) table: Table,
    pub(super) name: &'static str,
    value_type: PhantomData<fn() -> T>,
}

impl<T> Copy for Column<T> {}

impl<T> Clone for Column<T> {
    fn clone(&self) -> Self {
        *self
    }
}

/// A typed SQL expression. Rust values converted into expressions are bound at execution.
#[derive(Debug)]
#[must_use]
pub struct Expr<T> {
    pub(super) node: Node,
    pub(super) alias: Option<&'static str>,
    value_type: PhantomData<fn() -> T>,
}

impl<T> Clone for Expr<T> {
    fn clone(&self) -> Self {
        Self {
            node: self.node.clone(),
            alias: self.alias,
            value_type: PhantomData,
        }
    }
}

#[derive(Clone, Debug)]
#[must_use]
pub struct Order {
    expr: Node,
    direction: &'static str,
}

#[derive(Clone, Debug)]
pub(super) enum Node {
    Column(Table, &'static str),
    Param(Value),
    Binary(Box<Node>, &'static str, Box<Node>),
    Postfix(Box<Node>, &'static str),
    Not(Box<Node>),
    InList(Box<Node>, Vec<Node>),
    InQuery(Box<Node>, Box<Select>),
    Exists(Box<Select>),
    Function(&'static str, Vec<Node>),
    CountAll,
}

macro_rules! expression_methods {
    () => {
        /// Compare using SQL equality. Use is_null to test for NULL.
        pub fn eq(self, rhs: impl Into<Expr<T>>) -> Expr<bool> {
            self.compare(" = ", rhs.into())
        }

        pub fn ne(self, rhs: impl Into<Expr<T>>) -> Expr<bool> {
            self.compare(" <> ", rhs.into())
        }

        pub fn lt(self, rhs: impl Into<Expr<T>>) -> Expr<bool> {
            self.compare(" < ", rhs.into())
        }

        pub fn le(self, rhs: impl Into<Expr<T>>) -> Expr<bool> {
            self.compare(" <= ", rhs.into())
        }

        pub fn gt(self, rhs: impl Into<Expr<T>>) -> Expr<bool> {
            self.compare(" > ", rhs.into())
        }

        pub fn ge(self, rhs: impl Into<Expr<T>>) -> Expr<bool> {
            self.compare(" >= ", rhs.into())
        }

        fn compare(self, operator: &'static str, rhs: Expr<T>) -> Expr<bool> {
            Expr::new(self.into_node().binary(operator, rhs.node))
        }

        pub fn is_null(self) -> Expr<bool> {
            Expr::new(Node::Postfix(Box::new(self.into_node()), " IS NULL"))
        }

        pub fn is_not_null(self) -> Expr<bool> {
            Expr::new(Node::Postfix(Box::new(self.into_node()), " IS NOT NULL"))
        }

        /// Give this expression a column name when it appears in the SELECT projection.
        pub fn alias(self, alias: &'static str) -> Expr<T> {
            Expr {
                alias: Some(alias),
                ..Expr::new(self.into_node())
            }
        }

        /// Match a list of values. SQLite treats an empty list as false.
        pub fn in_values<V: Into<Expr<T>>>(
            self,
            values: impl IntoIterator<Item = V>,
        ) -> Expr<bool> {
            let values = values.into_iter().map(|value| value.into().node).collect();
            Expr::new(Node::InList(Box::new(self.into_node()), values))
        }

        /// Match values returned by a single-column query.
        pub fn in_query(self, query: Query<T>) -> Expr<bool> {
            Expr::new(Node::InQuery(
                Box::new(self.into_node()),
                Box::new(query.select),
            ))
        }

        pub fn asc(self) -> Order {
            Order {
                expr: self.into_node(),
                direction: " ASC",
            }
        }

        pub fn desc(self) -> Order {
            Order {
                expr: self.into_node(),
                direction: " DESC",
            }
        }

        /// Count non-NULL values.
        pub fn count(self) -> Expr<i64> {
            Expr::new(Node::Function("COUNT", vec![self.into_node()]))
        }
    };
}

impl<T: SqlValue> Column<T> {
    pub(super) const fn new(table: Table, name: &'static str) -> Self {
        Self {
            table,
            name,
            value_type: PhantomData,
        }
    }

    fn into_node(self) -> Node {
        Node::Column(self.table, self.name)
    }

    /// Read this column as an optional value, for example on the right of a left join.
    pub fn nullable(self) -> Expr<Option<T>> {
        Expr::from(self).nullable()
    }

    expression_methods!();
}

impl Column<String> {
    /// Test for a literal substring with SQLite's case-sensitive instr function.
    pub fn contains(self, text: impl Into<Expr<String>>) -> Expr<bool> {
        Expr::from(self).contains(text)
    }

    /// Match a SQLite LIKE pattern, in which percent and underscore are wildcards.
    pub fn like(self, pattern: impl Into<Expr<String>>) -> Expr<bool> {
        Expr::from(self).like(pattern)
    }
}

impl<T: SqlValue> Expr<T> {
    /// Read this expression as an optional value while keeping its projection alias.
    pub fn nullable(self) -> Expr<Option<T>> {
        Expr {
            alias: self.alias,
            ..Expr::new(self.node)
        }
    }

    expression_methods!();
}

impl<T> Expr<T> {
    pub(super) fn new(node: Node) -> Self {
        Self {
            node,
            alias: None,
            value_type: PhantomData,
        }
    }

    fn into_node(self) -> Node {
        self.node
    }
}

impl Expr<String> {
    /// Test for a literal substring with SQLite's case-sensitive instr function.
    pub fn contains(self, text: impl Into<Expr<String>>) -> Expr<bool> {
        let position = Expr::<i64>::new(Node::Function("INSTR", vec![self.node, text.into().node]));
        position.gt(0)
    }

    /// Match a SQLite LIKE pattern, in which percent and underscore are wildcards.
    pub fn like(self, pattern: impl Into<Expr<String>>) -> Expr<bool> {
        self.compare(" LIKE ", pattern.into())
    }
}

impl Expr<bool> {
    pub fn and(self, rhs: Self) -> Self {
        Self::new(self.node.binary(" AND ", rhs.node))
    }

    pub fn or(self, rhs: Self) -> Self {
        Self::new(self.node.binary(" OR ", rhs.node))
    }
}

impl Not for Expr<bool> {
    type Output = Self;

    fn not(self) -> Self {
        Self::new(Node::Not(Box::new(self.node)))
    }
}

impl<T: SqlValue> From<Column<T>> for Expr<T> {
    fn from(column: Column<T>) -> Self {
        Self::new(column.into_node())
    }
}

impl<T: SqlValue> From<T> for Expr<T> {
    fn from(value: T) -> Self {
        Self::new(Node::Param(value.into_value()))
    }
}

impl From<&str> for Expr<String> {
    fn from(value: &str) -> Self {
        value.to_owned().into()
    }
}

impl From<&String> for Expr<String> {
    fn from(value: &String) -> Self {
        value.as_str().into()
    }
}

impl From<&[u8]> for Expr<Vec<u8>> {
    fn from(value: &[u8]) -> Self {
        value.to_vec().into()
    }
}

impl<const N: usize> From<&[u8; N]> for Expr<Vec<u8>> {
    fn from(value: &[u8; N]) -> Self {
        value.as_slice().into()
    }
}

/// Count all rows in a result or group.
pub fn count_all() -> Expr<i64> {
    Expr::new(Node::CountAll)
}

impl Order {
    pub(super) fn write<'a>(&'a self, out: &mut Statement<'a>) {
        self.expr.write(out);
        out.sql.push_str(self.direction);
    }
}

impl Node {
    fn binary(self, operator: &'static str, rhs: Self) -> Self {
        Self::Binary(Box::new(self), operator, Box::new(rhs))
    }

    pub(super) fn write<'a>(&'a self, out: &mut Statement<'a>) {
        match self {
            Self::Column(table, column) => {
                out.identifier(table.qualifier());
                out.sql.push('.');
                out.identifier(column);
            }
            Self::Param(value) => out.bind(match value {
                Value::Null => Param::Null,
                Value::Integer(value) => Param::Integer(*value),
                Value::Real(value) => Param::Real(*value),
                Value::Text(value) => Param::Text(value),
                Value::Blob(value) => Param::Blob(value),
            }),
            Self::Binary(lhs, operator, rhs) => {
                out.sql.push('(');
                lhs.write(out);
                out.sql.push_str(operator);
                rhs.write(out);
                out.sql.push(')');
            }
            Self::Postfix(expr, operator) => {
                out.sql.push('(');
                expr.write(out);
                out.sql.push_str(operator);
                out.sql.push(')');
            }
            Self::Not(expr) => {
                out.sql.push_str("(NOT ");
                expr.write(out);
                out.sql.push(')');
            }
            Self::InList(expr, values) => {
                out.sql.push('(');
                expr.write(out);
                out.sql.push_str(" IN (");
                out.separated(values, ", ", |out, node| node.write(out));
                out.sql.push_str("))");
            }
            Self::InQuery(expr, select) => {
                out.sql.push('(');
                expr.write(out);
                out.sql.push_str(" IN (");
                select.write(out);
                out.sql.push_str("))");
            }
            Self::Exists(select) => {
                out.sql.push_str("EXISTS (");
                select.write(out);
                out.sql.push(')');
            }
            Self::Function(name, arguments) => {
                out.sql.push_str(name);
                out.sql.push('(');
                out.separated(arguments, ", ", |out, node| node.write(out));
                out.sql.push(')');
            }
            Self::CountAll => out.sql.push_str("COUNT(*)"),
        }
    }
}
