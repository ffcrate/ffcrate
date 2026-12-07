use std::path::Path;

use super::{
    Cursor, MAX_LIMIT, MAX_PAYLOAD, MAX_TEXT, Page, Query, Record, Reply, Status, identifier,
};
use crate::{
    Connection, Error, Param,
    query::{Column, Table},
};

const RECORDS: Table = Table::new("ff_records");
const COLLECTION: Column<String> = RECORDS.column("collection");
const ID: Column<String> = RECORDS.column("id");
const ORDINAL: Column<i32> = RECORDS.column("ordinal");
const ORIGINAL: Column<String> = RECORDS.column("original");
const SEARCHABLE: Column<String> = RECORDS.column("searchable");
const PAYLOAD: Column<Vec<u8>> = RECORDS.column("payload");
const REVISIONS: Table = Table::new("ff_revisions");
const REVISION_COLLECTION: Column<String> = REVISIONS.column("collection");
const REVISION: Column<i64> = REVISIONS.column("revision");

pub struct Store {
    connection: Connection,
    name: String,
}

impl Store {
    pub fn open(path: impl AsRef<Path>, name: &str) -> Result<Self, Error> {
        if !identifier(name, 64) {
            return Err(Error::input("invalid collection name"));
        }
        let mut connection = Connection::open(path)?;
        connection.execute("CREATE TABLE IF NOT EXISTS ff_records (collection TEXT NOT NULL, id TEXT NOT NULL, ordinal INTEGER NOT NULL, original TEXT NOT NULL, searchable TEXT NOT NULL, payload BLOB NOT NULL, PRIMARY KEY(collection,id))", &[])?;
        connection.execute("CREATE INDEX IF NOT EXISTS ff_records_order ON ff_records (collection,ordinal DESC,id DESC)", &[])?;
        connection.execute("CREATE TABLE IF NOT EXISTS ff_revisions (collection TEXT PRIMARY KEY NOT NULL, revision INTEGER NOT NULL)", &[])?;
        Ok(Self {
            connection,
            name: name.into(),
        })
    }

    pub fn revision(&mut self) -> Result<u64, Error> {
        revision(&mut self.connection, &self.name)
    }

    pub fn put(&mut self, value: &Record) -> Result<u64, Error> {
        if !identifier(&value.id, 100)
            || value.text.len() > MAX_TEXT
            || value.payload.len() > MAX_PAYLOAD
        {
            return Err(Error::input("invalid record"));
        }
        let name = &self.name;
        self.connection.transaction(|connection| {
            let lower = value.text.to_lowercase();
            let fields = [Param::Text(name), Param::Text(&value.id), Param::Integer(i64::from(value.order)),
                Param::Text(&value.text), Param::Text(&lower), Param::Blob(&value.payload)];
            let mut changed = connection.execute(
                "UPDATE ff_records SET ordinal=?3,original=?4,searchable=?5,payload=?6 WHERE collection=?1 AND id=?2 AND (ordinal<>?3 OR original<>?4 OR payload<>?6)",
                &fields,
            )?;
            if changed == 0 {
                changed = connection.execute(
                    "INSERT OR IGNORE INTO ff_records (collection,id,ordinal,original,searchable,payload) VALUES (?1,?2,?3,?4,?5,?6)",
                    &fields,
                )?;
            }
            change(connection, name, changed > 0)
        })
    }

    pub fn remove(&mut self, id: &str) -> Result<u64, Error> {
        if !identifier(id, 100) {
            return Err(Error::input("invalid record id"));
        }
        let name = &self.name;
        self.connection.transaction(|connection| {
            let changed = connection.apply(&RECORDS.delete(COLLECTION.eq(name).and(ID.eq(id))))?;
            change(connection, name, changed > 0)
        })
    }

    pub fn query(&mut self, query: &Query) -> Result<Page, Error> {
        if !(1..=MAX_LIMIT).contains(&query.limit)
            || query.text.len() > 256
            || query
                .after
                .as_ref()
                .is_some_and(|value| !identifier(&value.id, 100))
        {
            return Err(Error::input("invalid record query"));
        }
        let name = &self.name;
        self.connection.transaction(|connection| {
            let revision = revision(connection, name)?;
            let mut records = RECORDS.query().filter(COLLECTION.eq(name));
            if let Some(after) = &query.after {
                records = records.filter(
                    ORDINAL
                        .lt(after.order)
                        .or(ORDINAL.eq(after.order).and(ID.lt(&after.id))),
                );
            }
            let search = query.text.to_lowercase();
            for term in search.split_ascii_whitespace() {
                records = records.filter(SEARCHABLE.contains(term));
            }
            let records = records
                .order_by(ORDINAL.desc())
                .order_by(ID.desc())
                .limit(query.limit as u32 + 1)
                .select((ID, ORDINAL, ORIGINAL, PAYLOAD));
            let mut page = Page {
                revision,
                records: Vec::new(),
                next: None,
            };
            let mut bytes = 0;
            for (id, order, text, payload) in connection.fetch(&records)? {
                bytes += id.len() + text.len() + payload.len() * 2 + 20;
                if page.records.len() >= query.limit || bytes > 117_000 {
                    page.next = page.records.last().map(|record| Cursor {
                        order: record.order,
                        id: record.id.clone(),
                    });
                    break;
                }
                page.records.push(Record {
                    id,
                    order,
                    text,
                    payload,
                });
            }
            Ok(page)
        })
    }

    #[doc(hidden)]
    pub fn request(&mut self, verb: &str, fields: &[String]) -> Reply {
        let result = match (verb, fields) {
            ("query", _) => decode_query(fields)
                .and_then(|query| self.query(&query))
                .map(page_reply),
            ("remove", [id]) => self.remove(id).map(revision_reply),
            ("put", [id, order, text, payload]) => (|| {
                if payload.len() > MAX_PAYLOAD * 2 {
                    return Err(Error::input("invalid record bytes"));
                }
                let order = order
                    .parse()
                    .map_err(|_| Error::input("invalid record order"))?;
                let payload = ffcrate_system::wire::unhex(payload)
                    .ok_or_else(|| Error::input("invalid record bytes"))?;
                self.put(&Record {
                    id: id.clone(),
                    order,
                    text: text.clone(),
                    payload,
                })
                .map(revision_reply)
            })(),
            _ => Err(Error::input("invalid record operation")),
        };
        result.unwrap_or_else(failure)
    }

    #[doc(hidden)]
    pub fn watch_page(&mut self, fields: &[String]) -> Reply {
        self.request("query", fields)
    }
}

fn decode_query(fields: &[String]) -> Result<Query, Error> {
    let [text, limit, order, id] = fields else {
        return Err(Error::input("invalid record query"));
    };
    let limit = limit
        .parse()
        .map_err(|_| Error::input("invalid record limit"))?;
    let after = if id.is_empty() {
        None
    } else {
        Some(Cursor {
            order: order
                .parse()
                .map_err(|_| Error::input("invalid cursor order"))?,
            id: id.clone(),
        })
    };
    Ok(Query {
        text: text.clone(),
        limit,
        after,
    })
}

fn failure(error: Error) -> Reply {
    Reply::error(Status::Failed, error.to_string())
}

fn page_reply(page: Page) -> Reply {
    let (order, id) = page
        .next
        .map(|cursor| (cursor.order.to_string(), cursor.id))
        .unwrap_or_default();
    let mut fields = vec!["page".to_owned(), page.revision.to_string(), order, id];
    for record in page.records {
        fields.extend([
            record.id,
            record.order.to_string(),
            record.text,
            ffcrate_system::wire::hex(&record.payload),
        ]);
    }
    Reply::ready(fields)
}

fn revision_reply(value: u64) -> Reply {
    Reply::ready(vec!["revision".into(), value.to_string()])
}

fn revision(connection: &mut Connection, name: &str) -> Result<u64, Error> {
    let query = REVISIONS
        .query()
        .filter(REVISION_COLLECTION.eq(name))
        .select(REVISION);
    let revision = connection.fetch(&query)?.into_iter().next().unwrap_or(0);
    u64::try_from(revision).map_err(|_| Error::input("invalid revision"))
}

fn change(connection: &mut Connection, name: &str, changed: bool) -> Result<u64, Error> {
    if changed
        && connection.execute(
            "UPDATE ff_revisions SET revision=revision+1 WHERE collection=?1",
            &[Param::Text(name)],
        )? == 0
    {
        connection.execute(
            "INSERT INTO ff_revisions(collection,revision) VALUES (?1,1)",
            &[Param::Text(name)],
        )?;
    }
    revision(connection, name)
}
