//! Durable application records with stable pages and storage change subscriptions.
use ffcrate_system::{Operation, Reply, Request, Status};

const MAX_LIMIT: usize = 64;
const MAX_PAYLOAD: usize = 24 * 1024;
const MAX_TEXT: usize = 8192;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record {
    pub id: String,
    /// Timestamp, rank or other application-defined order. Newer records sort first.
    pub order: i32,
    pub text: String,
    pub payload: Vec<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cursor {
    pub order: i32,
    pub id: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Query {
    pub text: String,
    pub limit: usize,
    pub after: Option<Cursor>,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            text: String::new(),
            limit: 32,
            after: None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Page {
    pub revision: u64,
    pub records: Vec<Record>,
    pub next: Option<Cursor>,
}

impl Page {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != Status::Ready {
            return None;
        }
        let [tag, revision, order, id, fields @ ..] = reply.fields() else {
            return None;
        };
        if tag != "page" {
            return None;
        }
        let revision = revision.parse().ok()?;
        let next = if id.is_empty() {
            None
        } else {
            Some(Cursor {
                order: order.parse().ok()?,
                id: id.clone(),
            })
        };
        let groups = fields.chunks_exact(4);
        if !groups.remainder().is_empty() {
            return None;
        }
        let records = groups
            .map(|record| {
                Some(Record {
                    id: record[0].clone(),
                    order: record[1].parse().ok()?,
                    text: record[2].clone(),
                    payload: ffcrate_system::wire::unhex(&record[3])?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            revision,
            records,
            next,
        })
    }
}

/// A collection of application-defined byte payloads with searchable text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Collection {
    namespace: String,
    name: String,
}

impl Collection {
    pub fn new(namespace: impl Into<String>, name: impl Into<String>) -> Option<Self> {
        let collection = Self {
            namespace: namespace.into(),
            name: name.into(),
        };
        (identifier(&collection.namespace, 100) && identifier(&collection.name, 64))
            .then_some(collection)
    }

    pub fn put(&self, action: u64, value: &Record) -> Option<Request> {
        if !identifier(&value.id, 100)
            || value.text.len() > MAX_TEXT
            || value.payload.len() > MAX_PAYLOAD
        {
            return None;
        }
        Some(self.request(
            action,
            "put",
            [
                value.id.clone(),
                value.order.to_string(),
                value.text.clone(),
                ffcrate_system::wire::hex(&value.payload),
            ],
        ))
    }

    pub fn remove(&self, action: u64, id: &str) -> Option<Request> {
        identifier(id, 100).then(|| self.request(action, "remove", [id.to_owned()]))
    }

    pub fn query(&self, action: u64, query: &Query) -> Option<Request> {
        self.page(action, "query", query)
    }

    /// The callback receives the initial page and future committed revisions until stopped.
    pub fn watch(&self, action: u64, query: &Query) -> Option<Request> {
        self.page(action, "watch", query)
    }

    pub fn stop(&self, action: u64, watch: u64) -> Request {
        self.request(action, "stop", [watch.to_string()])
    }

    fn page(&self, action: u64, verb: &str, query: &Query) -> Option<Request> {
        if !(1..=MAX_LIMIT).contains(&query.limit)
            || query.text.len() > 256
            || query
                .after
                .as_ref()
                .is_some_and(|cursor| !identifier(&cursor.id, 100))
        {
            return None;
        }
        let (order, id) = query
            .after
            .as_ref()
            .map(|cursor| (cursor.order.to_string(), cursor.id.clone()))
            .unwrap_or_default();
        Some(self.request(
            action,
            verb,
            [query.text.clone(), query.limit.to_string(), order, id],
        ))
    }

    fn request<const N: usize>(&self, action: u64, verb: &str, fields: [String; N]) -> Request {
        let mut args = vec![self.namespace.clone(), self.name.clone(), verb.to_owned()];
        args.extend(fields);
        Request::new(action, Operation::RecordStore, args)
    }

    #[doc(hidden)]
    pub fn fields(fields: &[String]) -> Option<(&str, &str, &str, &[String])> {
        let [namespace, name, verb, args @ ..] = fields else {
            return None;
        };
        (identifier(namespace, 100) && identifier(name, 64))
            .then_some((namespace, name, verb, args))
    }
}

fn identifier(value: &str, max: usize) -> bool {
    !value.is_empty()
        && value.len() <= max
        && !value.starts_with('.')
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._".contains(&byte))
}

#[cfg(any(
    windows,
    target_vendor = "apple",
    target_os = "linux",
    target_os = "android"
))]
mod native;
#[cfg(any(
    windows,
    target_vendor = "apple",
    target_os = "linux",
    target_os = "android"
))]
pub use native::Store;
