use crate::{Reply, Status};
use alloc::string::String;

/// A caller-owned resource locator within the grants of the host.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Source(String);

impl Source {
    pub fn new(locator: impl Into<String>) -> Option<Self> {
        let locator = locator.into();
        if locator.is_empty() || locator.len() > 8_192 || locator.chars().any(char::is_control) {
            return None;
        }
        let valid_scheme = |scheme: &str| {
            (scheme.len() == 1 && scheme.as_bytes()[0].is_ascii_alphabetic())
                || ["https", "http", "file", "content", "blob", "asset", "ph"].contains(&scheme)
        };
        if locator
            .split_once(':')
            .is_some_and(|(scheme, _)| !valid_scheme(scheme))
        {
            return None;
        }
        Some(Self(locator))
    }

    pub fn locator(&self) -> &str {
        &self.0
    }
}

/// A file or browser resource prepared by the host.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Output {
    pub locator: String,
    pub mime_type: String,
}

impl Output {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != Status::Ready {
            return None;
        }
        let [locator, mime_type] = reply.fields() else {
            return None;
        };
        Some(Self {
            locator: locator.clone(),
            mime_type: mime_type.clone(),
        })
    }
}
