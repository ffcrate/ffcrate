//! Publish compact widget state. The operating system controls refresh timing.
#![no_std]
extern crate alloc;

use alloc::{
    string::{String, ToString},
    vec,
};
use ffcrate_system::{Operation, Request};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Snapshot {
    pub title: String,
    pub detail: String,
    /// Validated app link or a same-app custom scheme URL.
    pub open_url: String,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Widget(String);

impl Widget {
    pub fn new(kind: impl Into<String>) -> Option<Self> {
        let kind = kind.into();
        (!kind.is_empty()
            && kind.len() <= 64
            && kind
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte)))
        .then_some(Self(kind))
    }

    pub fn publish(&self, action: u64, snapshot: &Snapshot) -> Option<Request> {
        let link = &snapshot.open_url;
        if link.len() > 2048
            || link.chars().any(|ch| ch.is_control() || ch.is_whitespace())
            || (!link.is_empty() && !link.contains("://"))
        {
            return None;
        }
        Some(Request::new(
            action,
            Operation::Widgets,
            vec![
                "publish".into(),
                self.0.clone(),
                snapshot.title.chars().take(128).collect(),
                snapshot.detail.chars().take(512).collect(),
                link.clone(),
                snapshot.updated_at_ms.to_string(),
            ],
        ))
    }

    pub fn refresh(&self, action: u64) -> Request {
        Request::new(
            action,
            Operation::Widgets,
            vec!["refresh".into(), self.0.clone()],
        )
    }

    /// Ask Android's launcher to show its add-widget confirmation when supported.
    pub fn request_pin(&self, action: u64) -> Request {
        Request::new(
            action,
            Operation::Widgets,
            vec!["pin".into(), self.0.clone()],
        )
    }
}
