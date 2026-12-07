//! Remote push registration and acknowledged inbox events.
use alloc::{
    string::{String, ToString},
    vec,
    vec::Vec,
};
use ffcrate_system::{Operation, Reply, Request, Status, wire};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Distributor {
    pub package: String,
    pub name: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PushEvent {
    Endpoint(String),
    Pending,
    RegistrationFailed(String),
    TemporarilyUnavailable,
    Unregistered,
    Message { receipt: String, encrypted: Vec<u8> },
}

impl PushEvent {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != Status::Ready {
            return None;
        }
        let [tag, values @ ..] = reply.fields() else {
            return None;
        };
        Some(match (tag.as_str(), values) {
            ("endpoint", [url]) => Self::Endpoint(url.clone()),
            ("pending", []) => Self::Pending,
            ("registration_failed", [reason]) => Self::RegistrationFailed(reason.clone()),
            ("temporarily_unavailable", []) => Self::TemporarilyUnavailable,
            ("unregistered", []) => Self::Unregistered,
            ("message", [receipt, payload]) => Self::Message {
                receipt: receipt.clone(),
                encrypted: wire::unhex(payload)?,
            },
            _ => return None,
        })
    }
}

/// Android UnifiedPush connector. The server sends RFC 8291-encrypted payloads
/// to the endpoint, and the receiving application owns the content keys.
pub struct AndroidPush;

/// Base64url receiver credentials to provision alongside a registered endpoint.
#[derive(Clone, Eq, PartialEq)]
pub struct WebPushKeys {
    pub p256dh: String,
    pub auth: String,
}

impl WebPushKeys {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != Status::Ready {
            return None;
        }
        let [tag, p256dh, auth] = reply.fields() else {
            return None;
        };
        let valid = |value: &str, count| {
            value.len() == count
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        };
        (tag == "keys" && valid(p256dh, 87) && valid(auth, 22)).then(|| Self {
            p256dh: p256dh.clone(),
            auth: auth.clone(),
        })
    }
}
impl AndroidPush {
    /// Android 12 and newer can produce Android Keystore-backed subscriber keys.
    pub fn key_material(action: u64) -> Request {
        command(action, "key_material", [])
    }

    pub fn decrypt(action: u64, ciphertext: &[u8]) -> Option<Request> {
        (!ciphertext.is_empty() && ciphertext.len() <= 4096)
            .then(|| command(action, "decrypt", [wire::hex(ciphertext)]))
    }

    pub fn decrypted_from_reply(reply: &Reply) -> Option<Vec<u8>> {
        if reply.status != Status::Ready {
            return None;
        }
        let [tag, body] = reply.fields() else {
            return None;
        };
        (tag == "decrypted" && body.len() <= 7986)
            .then(|| wire::unhex(body))
            .flatten()
    }

    /// Opt in to background call presentation and restrict image attachments to
    /// named HTTPS hosts. With an empty host list, attachments remain app-owned.
    pub fn configure_presentation(
        action: u64,
        calls: bool,
        attachment_hosts: &[&str],
    ) -> Option<Request> {
        if attachment_hosts.len() > 12
            || attachment_hosts.iter().any(|host| {
                host.len() > 200
                    || !host.contains('.')
                    || !host.split('.').all(|part| {
                        !part.is_empty()
                            && part
                                .bytes()
                                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                    })
            })
        {
            return None;
        }
        let mut fields = vec![
            "presentation".into(),
            if calls { "1".into() } else { "0".into() },
        ];
        fields.extend(
            attachment_hosts
                .iter()
                .map(|host| host.to_ascii_lowercase()),
        );
        Some(Request::new(action, Operation::RemotePush, fields))
    }

    pub fn distributors(action: u64) -> Request {
        command(action, "distributors", [])
    }
    pub fn watch(action: u64) -> Request {
        command(action, "watch", [])
    }
    pub fn stop(action: u64) -> Request {
        command(action, "stop", [])
    }
    pub fn unregister(action: u64) -> Request {
        command(action, "unregister", [])
    }

    pub fn register(
        action: u64,
        distributor: &str,
        vapid_key: Option<&str>,
        purpose: &str,
    ) -> Option<Request> {
        let vapid = vapid_key.unwrap_or_default();
        if distributor.len() > 200
            || distributor.is_empty()
            || !distributor
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_'))
            || (!vapid.is_empty()
                && (vapid.len() != 87
                    || !vapid
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))))
            || purpose.len() > 100
        {
            return None;
        }
        Some(command(
            action,
            "register",
            [
                distributor.to_string(),
                vapid.to_string(),
                purpose.to_string(),
            ],
        ))
    }

    pub fn acknowledge(action: u64, receipt: &str) -> Option<Request> {
        (receipt.len() == 64 && receipt.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .then(|| command(action, "ack", [receipt.to_ascii_lowercase()]))
    }

    pub fn distributors_from_reply(reply: &Reply) -> Option<Vec<Distributor>> {
        if reply.status != Status::Ready {
            return None;
        }
        let [tag, fields @ ..] = reply.fields() else {
            return None;
        };
        if tag != "distributors" {
            return None;
        }
        let pairs = fields.chunks_exact(2);
        pairs.remainder().is_empty().then(|| {
            pairs
                .map(|pair| Distributor {
                    package: pair[0].clone(),
                    name: pair[1].clone(),
                })
                .collect()
        })
    }
}

fn command<const N: usize>(action: u64, verb: &str, args: [String; N]) -> Request {
    let mut fields = vec![verb.into()];
    fields.extend(args);
    Request::new(action, Operation::RemotePush, fields)
}
