//! Capture the visible bounds of a component into a PNG.
use ffcrate_system::{Operation, Reply, Request, Status};

pub fn capture(action: u64, key: u64) -> Request {
    Request::new(action, Operation::Snapshot, vec![key.to_string()])
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Image {
    pub locator: String,
    pub width: u32,
    pub height: u32,
}

impl Image {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [locator, width, height] = reply.fields() else {
            return None;
        };
        (reply.status == Status::Ready).then_some(())?;
        Some(Self {
            locator: locator.clone(),
            width: width.parse().ok()?,
            height: height.parse().ok()?,
        })
    }
}
