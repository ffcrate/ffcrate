# Compose SQLite queries

Build SQLite reads and writes from typed Rust expressions. Keep filters and queries as values, and pass them to the database when you need the result.

## Read from a table

Enable the `db` feature on `ffcrate` to use `ffcrate::db`. Import `ffcrate_db` directly when using the database package on its own. Declare the tables and columns used by your queries alongside the code that owns their schema. Use SQLite migrations to create or upgrade the tables.

```rust
use ffcrate::db::{Connection, Error, Migration, query::{Column, Query, Table}};

const ORDERS: Table = Table::new("orders");
const ID: Column<i64> = ORDERS.column("id");
const TITLE: Column<String> = ORDERS.column("title");
const STATUS: Column<String> = ORDERS.column("status");
const TOTAL: Column<i64> = ORDERS.column("total_cents");

fn open_orders(minimum_cents: Option<i64>) -> Query<(i64, String)> {
    ORDERS.query()
        .filter(STATUS.eq("open"))
        .filter_if(minimum_cents.map(|cents| TOTAL.ge(cents)))
        .order_by(TOTAL.desc())
        .order_by(ID.asc())
        .limit(20)
        .select((ID, TITLE))
}

fn main() -> Result<(), Error> {
    let mut db = Connection::memory()?;
    db.migrate(&[Migration {
        version: 1,
        sql: "CREATE TABLE orders (id INTEGER PRIMARY KEY, title TEXT NOT NULL,
                                  status TEXT NOT NULL, total_cents INTEGER NOT NULL);",
    }])?;
    let order = ORDERS.insert([
        ID.set(1), TITLE.set("Labels"), STATUS.set("open"), TOTAL.set(1200),
    ]);
    let query = open_orders(Some(1000));
    let rows = db.transaction(|db| {
        db.apply(&order)?;
        db.fetch(&query)
    })?;
    assert_eq!(rows, vec![(1, String::from("Labels"))]);
    Ok(())
}
```

Each `filter` adds an AND condition. Combine conditions with `and`, `or` and `!`, or return an `Expr<bool>` from a shared function. Use `select(TITLE)` for scalar values or `select((ID, TITLE))` for tuples. A query without an explicit projection returns rows of SQLite `Value`s.

## Extend a query

| Need | Use |
| --- | --- |
| Compare columns | `LEFT_ID.eq(RIGHT_ID)`, with the same Rust value type on both sides |
| Test for SQL NULL | `column.is_null()` or `column.is_not_null()` |
| Match text | `TITLE.contains("label")` for a case-sensitive literal substring or `TITLE.like("label%")` for a SQLite pattern |
| Join or group | `inner_join`, `left_join`, `group_by`, `having` and `count_all()` |
| Use another query | `in_query` for a single column, `exists` for an existence check or `subquery` as a named source |
| Page through results | Append sort keys with `order_by`, including a unique tie breaker, then use `limit` and `offset` |

Use `Column<Option<T>>` for nullable columns and `column.nullable()` for a non-nullable column that may be missing on the right of a left join. An absent value decodes to `None`. SQLite checks the schema, and `fetch` returns an error when the result cannot be decoded into its declared Rust type.

The methods build clauses of one SQL `SELECT`. To filter the results of a limit, make the limited query the source of a new query. Give computed columns explicit names with `alias` before referencing them from the outer query.

```rust
let top = ORDERS.query()
    .order_by(TOTAL.desc())
    .order_by(ID.asc())
    .limit(10)
    .select((ID, TITLE, STATUS))
    .subquery("top_orders");
let title = top.column::<String>("title");
let status = top.column::<String>("status");
let id = top.column::<i64>("id");
let open_in_top_ten = top.query()
    .filter(status.eq("open"))
    .order_by(id.asc())
    .select(title);
let titles = db.fetch(&open_in_top_ten)?;
```

## Write and inspect queries

Use `Table::insert`, `Table::update` and `Table::delete` with `Connection::apply`. Updates and deletes take a predicate. Run related reads and writes together in `Connection::transaction`. Propagate errors with `?` to roll back the sequence.

```rust
let id = 1;
let close_order = ORDERS.update(ID.eq(id), [STATUS.set("closed")]);
let read_status = ORDERS.query().filter(ID.eq(id)).select(STATUS);
let status = db.transaction(|db| {
    db.apply(&close_order)?;
    db.fetch(&read_status)
})?;
```

Call `compile()` on a query to inspect the generated SQL and ordered bind parameters. Identifiers are quoted and values are bound separately. Use `Migration` for DDL and `Connection::query` or `Connection::execute` with `Param` for statements that need custom SQL.

Queries run synchronously on the native connection. Keep that connection with the data owner or service that runs it. Use the records collection API when a feature needs the same observable record pages on native hosts and in a browser.

[Query API](/api/rust/ffcrate_db/query/) · [Records API](/api/rust/ffcrate_db/records/)
