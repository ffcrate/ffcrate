use crate::{Operation, Reply, Request, Status};
use alloc::{
    string::{String, ToString},
    vec,
    vec::Vec,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Permission {
    Camera,
    Microphone,
    Location,
    Contacts,
    Calendar,
    Speech,
    Notifications,
    ScreenCapture,
}

impl Permission {
    fn name(self) -> &'static str {
        match self {
            Self::Camera => "camera",
            Self::Microphone => "microphone",
            Self::Location => "location",
            Self::Contacts => "contacts",
            Self::Calendar => "calendar",
            Self::Speech => "speech",
            Self::Notifications => "notifications",
            Self::ScreenCapture => "screen_capture",
        }
    }

    pub fn status(self, action: u64) -> Request {
        request(
            action,
            Operation::Permission,
            "status",
            &[self.name().into()],
        )
    }

    /// Ask from a visible application action.
    pub fn request(self, action: u64) -> Request {
        request(
            action,
            Operation::Permission,
            "request",
            &[self.name().into()],
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PermissionStatus {
    Undetermined,
    Granted,
    Limited,
    Denied,
    Restricted,
    Unsupported,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Authorization {
    pub status: PermissionStatus,
    pub can_request: bool,
}

impl Authorization {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [status, ask] = ready(reply)? else {
            return None;
        };
        Some(Self {
            status: match status.as_str() {
                "undetermined" => PermissionStatus::Undetermined,
                "granted" => PermissionStatus::Granted,
                "limited" => PermissionStatus::Limited,
                "denied" => PermissionStatus::Denied,
                "restricted" => PermissionStatus::Restricted,
                "unsupported" => PermissionStatus::Unsupported,
                _ => return None,
            },
            can_request: ask == "1",
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Lifecycle {
    Foreground,
    Inactive,
    Background,
}

impl Lifecycle {
    pub fn read(action: u64) -> Request {
        request(action, Operation::Lifecycle, "read", &[])
    }
    pub fn subscribe(action: u64) -> Request {
        request(action, Operation::Lifecycle, "watch", &[])
    }
    pub fn unsubscribe(action: u64) -> Request {
        request(action, Operation::Lifecycle, "stop", &[])
    }
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [state] = ready(reply)? else { return None };
        Some(match state.as_str() {
            "foreground" => Self::Foreground,
            "inactive" => Self::Inactive,
            "background" => Self::Background,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Contact {
    pub id: String,
    pub name: String,
    pub phone: String,
    pub email: String,
}

impl Contact {
    pub fn list(action: u64, offset: u32, limit: u16) -> Request {
        request(
            action,
            Operation::Contacts,
            "list",
            &[offset.to_string(), limit.clamp(1, 200).to_string()],
        )
    }
    /// Open the platform contact editor with caller-supplied initial values.
    pub fn compose(action: u64, name: &str, phone: &str, email: &str) -> Request {
        request(
            action,
            Operation::Contacts,
            "compose",
            &[bounded(name), bounded(phone), bounded(email)],
        )
    }
    pub fn from_reply(reply: &Reply) -> Option<Vec<Self>> {
        let fields = ready(reply)?;
        fields.len().is_multiple_of(4).then(|| {
            fields
                .chunks_exact(4)
                .map(|row| Self {
                    id: row[0].clone(),
                    name: row[1].clone(),
                    phone: row[2].clone(),
                    email: row[3].clone(),
                })
                .collect()
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CalendarEvent {
    pub id: String,
    pub title: String,
    pub start_ms: i64,
    pub end_ms: i64,
}

impl CalendarEvent {
    pub fn list(action: u64, start_ms: i64, end_ms: i64, limit: u16) -> Option<Request> {
        valid_interval(start_ms, end_ms).then(|| {
            request(
                action,
                Operation::Calendar,
                "list",
                &[
                    start_ms.to_string(),
                    end_ms.to_string(),
                    limit.clamp(1, 200).to_string(),
                ],
            )
        })
    }
    pub fn compose(action: u64, title: &str, start_ms: i64, end_ms: i64) -> Option<Request> {
        valid_interval(start_ms, end_ms).then(|| {
            request(
                action,
                Operation::Calendar,
                "compose",
                &[bounded(title), start_ms.to_string(), end_ms.to_string()],
            )
        })
    }
    pub fn from_reply(reply: &Reply) -> Option<Vec<Self>> {
        let fields = ready(reply)?;
        if !fields.len().is_multiple_of(4) {
            return None;
        }
        fields
            .chunks_exact(4)
            .map(|row| {
                Some(Self {
                    id: row[0].clone(),
                    title: row[1].clone(),
                    start_ms: row[2].parse().ok()?,
                    end_ms: row[3].parse().ok()?,
                })
            })
            .collect()
    }
}

fn valid_interval(start: i64, end: i64) -> bool {
    end.checked_sub(start)
        .is_some_and(|span| (1..=366 * 86_400_000).contains(&span))
}

pub fn mail(action: u64, to: &str, subject: &str, body: &str) -> Request {
    request(
        action,
        Operation::Composer,
        "mail",
        &[bounded(to), bounded(subject), bounded(body)],
    )
}
pub fn sms(action: u64, to: &str, body: &str) -> Request {
    request(
        action,
        Operation::Composer,
        "sms",
        &[bounded(to), bounded(body)],
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Composition {
    Presented,
    Sent,
    Saved,
    Cancelled,
}
impl Composition {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [outcome] = ready(reply)? else {
            return None;
        };
        Some(match outcome.as_str() {
            "presented" => Self::Presented,
            "sent" => Self::Sent,
            "saved" => Self::Saved,
            "cancelled" => Self::Cancelled,
            _ => return None,
        })
    }
}

pub struct StoreReview;
impl StoreReview {
    pub fn request(action: u64) -> Request {
        request(action, Operation::StoreReview, "request", &[])
    }
    pub fn listing(action: u64, url: &str) -> Option<Request> {
        (url.starts_with("https://")
            && url.len() <= 2048
            && !url.chars().any(|c| c.is_control() || c.is_whitespace()))
        .then(|| request(action, Operation::StoreReview, "listing", &[url.into()]))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CaptureEvent {
    Screenshot,
    Recording,
    Stopped,
    Idle,
}

pub struct ScreenCapture;
impl ScreenCapture {
    pub fn protect(action: u64, enabled: bool) -> Request {
        request(
            action,
            Operation::ScreenCapture,
            "protect",
            &[if enabled { "1".into() } else { "0".into() }],
        )
    }
    pub fn observe(action: u64) -> Request {
        request(action, Operation::ScreenCapture, "watch", &[])
    }
    pub fn stop(action: u64) -> Request {
        request(action, Operation::ScreenCapture, "stop", &[])
    }
    pub fn from_reply(reply: &Reply) -> Option<CaptureEvent> {
        let [event] = ready(reply)? else { return None };
        Some(match event.as_str() {
            "screenshot" => CaptureEvent::Screenshot,
            "recording" => CaptureEvent::Recording,
            "stopped" => CaptureEvent::Stopped,
            "idle" => CaptureEvent::Idle,
            _ => return None,
        })
    }
}

/// Short-lived Apple credentials. Do not copy the token or code into diagnostics.
pub struct AppleCredential {
    pub user: String,
    pub identity_token: String,
    pub authorization_code: String,
    pub email: Option<String>,
}

impl AppleCredential {
    pub fn sign_in(action: u64, nonce: &str, state: &str, email: bool) -> Option<Request> {
        let valid = |value: &str| {
            !value.is_empty()
                && value.len() <= 512
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-._".contains(&byte))
        };
        (valid(nonce) && valid(state)).then(|| {
            request(
                action,
                Operation::AppleAuthentication,
                "sign_in",
                &[
                    nonce.into(),
                    state.into(),
                    if email { "1".into() } else { "0".into() },
                ],
            )
        })
    }
    pub fn from_reply(reply: &Reply, expected_state: &str) -> Option<Self> {
        let [user, token, code, email, state] = ready(reply)? else {
            return None;
        };
        (state == expected_state && !state.is_empty()).then(|| Self {
            user: user.clone(),
            identity_token: token.clone(),
            authorization_code: code.clone(),
            email: (!email.is_empty()).then(|| email.clone()),
        })
    }
}

fn bounded(text: &str) -> String {
    text.chars().take(8192).collect()
}
fn ready(reply: &Reply) -> Option<&[String]> {
    (reply.status == Status::Ready).then_some(reply.fields())
}
fn request(action: u64, operation: Operation, verb: &str, values: &[String]) -> Request {
    let mut fields = vec![verb.into()];
    fields.extend_from_slice(values);
    Request::new(action, operation, fields)
}
