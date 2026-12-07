use alloc::{
    string::{String, ToString},
    vec,
    vec::Vec,
};

use crate::{Operation, Reply, Request, Status, wire};

/// A file in the browser's origin-private storage. Contents are binary and limited to 48 KiB per request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BrowserFile(String);

impl BrowserFile {
    pub const MAX_BYTES: usize = 48 * 1024;

    pub fn new(name: impl Into<String>) -> Option<Self> {
        let name = name.into();
        (!name.is_empty()
            && name.len() <= 255
            && !matches!(name.as_str(), "." | "..")
            && !name.contains(['/', '\\'])
            && !name.chars().any(char::is_control))
        .then_some(Self(name))
    }

    pub fn read(&self, action: u64) -> Request {
        self.request(action, "read", String::new())
    }

    pub fn write(&self, action: u64, bytes: &[u8]) -> Option<Request> {
        (bytes.len() <= Self::MAX_BYTES).then(|| self.request(action, "write", wire::hex(bytes)))
    }

    pub fn delete(&self, action: u64) -> Request {
        self.request(action, "delete", String::new())
    }

    pub fn read_from_reply(reply: &Reply) -> Option<Vec<u8>> {
        reply_bytes(reply, Self::MAX_BYTES)
    }

    fn request(&self, action: u64, name: &str, data: String) -> Request {
        Request::new(
            action,
            Operation::BrowserFile,
            vec![name.into(), self.0.clone(), data],
        )
    }
}

/// Obtain bytes from the host's secure random number generator.
pub fn random(action: u64, bytes: usize) -> Option<Request> {
    (bytes <= 32 * 1024).then(|| Request::new(action, Operation::Random, vec![bytes.to_string()]))
}

pub fn random_from_reply(reply: &Reply) -> Option<Vec<u8>> {
    reply_bytes(reply, 32 * 1024)
}

fn reply_bytes(reply: &Reply, max: usize) -> Option<Vec<u8>> {
    let [data] = reply.fields() else { return None };
    if reply.status != Status::Ready || data.len() > max * 2 {
        return None;
    }
    wire::unhex(data)
}
