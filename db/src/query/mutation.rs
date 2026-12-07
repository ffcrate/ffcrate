use super::{Column, Expr, SqlValue, Statement, Table, expression::Node};
use crate::Error;

/// A typed column assignment for an insert or update.
#[derive(Clone, Debug)]
#[must_use]
pub struct Assignment {
    table: Table,
    column: &'static str,
    value: Node,
}

impl<T: SqlValue> Column<T> {
    pub fn set(self, value: impl Into<Expr<T>>) -> Assignment {
        Assignment {
            table: self.table,
            column: self.name,
            value: value.into().node,
        }
    }
}

/// A deferred write to a single table. Use the original table name as the write target.
#[derive(Clone, Debug)]
#[must_use]
pub struct Command {
    table: Table,
    kind: Write,
}

#[derive(Clone, Debug)]
enum Write {
    Insert(Vec<Assignment>),
    Update(Vec<Assignment>, Expr<bool>),
    Delete(Expr<bool>),
}

impl Table {
    /// Insert a row. An empty list inserts the table's default values.
    pub fn insert(self, values: impl IntoIterator<Item = Assignment>) -> Command {
        Command {
            table: self,
            kind: Write::Insert(values.into_iter().collect()),
        }
    }

    /// Replace the given columns in rows matching the predicate.
    pub fn update(
        self,
        predicate: Expr<bool>,
        values: impl IntoIterator<Item = Assignment>,
    ) -> Command {
        Command {
            table: self,
            kind: Write::Update(values.into_iter().collect(), predicate),
        }
    }

    /// Delete rows matching the predicate.
    pub fn delete(self, predicate: Expr<bool>) -> Command {
        Command {
            table: self,
            kind: Write::Delete(predicate),
        }
    }
}

impl Command {
    /// Validate column assignments and render parameterized SQL.
    pub fn compile(&self) -> Result<Statement<'_>, Error> {
        if self.table.alias.is_some() {
            return Err(Error::input(
                "use the original table name as the write target",
            ));
        }
        let mut out = Statement::default();
        match &self.kind {
            Write::Insert(values) => {
                self.check_assignments(values)?;
                out.sql.push_str("INSERT INTO ");
                out.identifier(self.table.name);
                if values.is_empty() {
                    out.sql.push_str(" DEFAULT VALUES");
                } else {
                    out.sql.push_str(" (");
                    out.separated(values, ", ", |out, assignment| {
                        out.identifier(assignment.column)
                    });
                    out.sql.push_str(") VALUES (");
                    out.separated(values, ", ", |out, assignment| assignment.value.write(out));
                    out.sql.push(')');
                }
            }
            Write::Update(values, predicate) => {
                self.check_assignments(values)?;
                if values.is_empty() {
                    return Err(Error::input("update needs at least one column assignment"));
                }
                out.sql.push_str("UPDATE ");
                out.identifier(self.table.name);
                out.sql.push_str(" SET ");
                out.separated(values, ", ", |out, assignment| {
                    out.identifier(assignment.column);
                    out.sql.push_str(" = ");
                    assignment.value.write(out);
                });
                out.sql.push_str(" WHERE ");
                predicate.node.write(&mut out);
            }
            Write::Delete(predicate) => {
                out.sql.push_str("DELETE FROM ");
                out.identifier(self.table.name);
                out.sql.push_str(" WHERE ");
                predicate.node.write(&mut out);
            }
        }
        Ok(out)
    }

    fn check_assignments(&self, values: &[Assignment]) -> Result<(), Error> {
        for (index, assignment) in values.iter().enumerate() {
            if assignment.table != self.table {
                return Err(Error::input("column assignment belongs to another table"));
            }
            if values[..index]
                .iter()
                .any(|other| other.column.eq_ignore_ascii_case(assignment.column))
            {
                return Err(Error::input("column is assigned more than once"));
            }
        }
        Ok(())
    }
}
