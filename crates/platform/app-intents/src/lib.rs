//! Application launch actions. Apple discovers a signed target's declarations at build time.
#![no_std]
extern crate alloc;

use alloc::{string::String, vec, vec::Vec};
use ffcrate_system::{Operation, Request};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shortcut {
    id: String,
    title: String,
    url: String,
}

impl Shortcut {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        url: impl Into<String>,
    ) -> Option<Self> {
        let (id, title, url) = (id.into(), title.into(), url.into());
        let (scheme, destination) = url.split_once("://")?;
        if id.is_empty()
            || id.len() > 64
            || !id
                .bytes()
                .all(|character| character.is_ascii_alphanumeric() || b"-_.".contains(&character))
            || title.is_empty()
            || title.len() > 144
            || title.chars().any(char::is_control)
            || scheme.is_empty()
            || !scheme
                .bytes()
                .all(|character| character.is_ascii_alphanumeric() || b"+-.".contains(&character))
            || !scheme.as_bytes()[0].is_ascii_alphabetic()
            || scheme.eq_ignore_ascii_case("file")
            || destination.is_empty()
            || url.len() > 2048
            || url.contains(['#', '\\'])
            || url.chars().any(|ch| ch.is_whitespace() || ch.is_control())
        {
            return None;
        }
        Some(Self { id, title, url })
    }

    pub fn pin(&self, action: u64) -> Request {
        Request::new(
            action,
            Operation::AppShortcuts,
            vec![
                "pin".into(),
                self.id.clone(),
                self.title.clone(),
                self.url.clone(),
            ],
        )
    }

    pub fn replace_dynamic(action: u64, shortcuts: &[Self]) -> Option<Request> {
        if shortcuts.len() > 16
            || shortcuts.iter().enumerate().any(|(index, shortcut)| {
                shortcuts[..index]
                    .iter()
                    .any(|other| other.id == shortcut.id)
            })
        {
            return None;
        }
        let mut fields = Vec::with_capacity(1 + shortcuts.len() * 3);
        fields.push("replace".into());
        for shortcut in shortcuts {
            fields.extend([
                shortcut.id.clone(),
                shortcut.title.clone(),
                shortcut.url.clone(),
            ]);
        }
        Some(Request::new(action, Operation::AppShortcuts, fields))
    }
}
