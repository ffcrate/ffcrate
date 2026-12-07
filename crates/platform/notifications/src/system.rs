use alloc::{collections::VecDeque, string::String, vec::Vec};
use core::time::Duration;

/// Numbers used by the native and browser bridge. Check each capability
/// independently, since app identity can change the features available.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum Capability {
    Display = 1,
    Schedule = 2,
    Actions = 4,
    Inventory = 8,
    Channels = 16,
    Badge = 32,
    Push = 64,
    DismissEvents = 128,
    ApplePush = 256,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities(pub u16);

impl Capabilities {
    pub const fn supports(self, capability: Capability) -> bool {
        self.0 & capability as u16 != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Unsupported,
    NotDetermined,
    Denied,
    Granted,
    Provisional,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Importance {
    Low,
    Default,
    High,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub description: String,
    pub importance: Importance,
}

impl Channel {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: String::new(),
            importance: Importance::Default,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationAction {
    pub id: String,
    pub label: String,
}

impl NotificationAction {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Delivery {
    #[default]
    Now,
    /// UTC milliseconds since the Unix epoch. Timing is subject to OS policy.
    At(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub id: String,
    pub title: String,
    pub body: String,
    pub channel: String,
    pub payload: String,
    pub route: String,
    pub silent: bool,
    pub delivery: Delivery,
    pub actions: Vec<NotificationAction>,
}

impl Notification {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            body: String::new(),
            channel: String::new(),
            payload: String::new(),
            route: String::new(),
            silent: false,
            delivery: Delivery::Now,
            actions: Vec::new(),
        }
    }

    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = body.into();
        self
    }

    pub fn channel(mut self, channel: impl Into<String>) -> Self {
        self.channel = channel.into();
        self
    }

    pub fn activation(mut self, route: impl Into<String>, payload: impl Into<String>) -> Self {
        self.route = route.into();
        self.payload = payload.into();
        self
    }

    pub const fn at(mut self, epoch_millis: u64) -> Self {
        self.delivery = Delivery::At(epoch_millis);
        self
    }

    pub const fn silent(mut self, enabled: bool) -> Self {
        self.silent = enabled;
        self
    }

    pub fn action(mut self, action: NotificationAction) -> Self {
        self.actions.push(action);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    Capabilities,
    Permission,
    RequestPermission,
    Post(Notification),
    Cancel(String),
    Clear,
    Inventory,
    SetChannel(Channel),
    SetBadge(u32),
    PushStatus,
    SubscribePush { application_server_key: String },
    UnsubscribePush,
    RegisterApplePush,
    UnregisterApplePush,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// The scene action ID for the response. Zero is reserved for host events.
    pub callback: u64,
    pub operation: Operation,
}

impl Request {
    pub const fn new(callback: u64, operation: Operation) -> Self {
        Self {
            callback,
            operation,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.callback == 0 {
            return Err("A response action ID must be nonzero");
        }
        match &self.operation {
            Operation::Post(notice) => {
                if !valid_id(&notice.id)
                    || !valid_text(&notice.title, 256)
                    || notice.title.trim().is_empty()
                    || !valid_text(&notice.body, 2_048)
                    || !valid_text(&notice.payload, 2_048)
                    || !valid_route(&notice.route)
                    || (!notice.channel.is_empty() && !valid_id(&notice.channel))
                    || matches!(notice.delivery, Delivery::At(ms) if ms == 0 || ms > 8_640_000_000_000_000)
                {
                    return Err("Invalid notification ID, content, route, channel or delivery");
                }
                if notice.actions.len() > 4
                    || notice.actions.iter().enumerate().any(|(index, action)| {
                        !valid_id(&action.id)
                            || action.id == "default"
                            || !valid_text(&action.label, 128)
                            || action.label.trim().is_empty()
                            || notice.actions[..index]
                                .iter()
                                .any(|previous| previous.id == action.id)
                    })
                {
                    return Err("Use up to four uniquely identified notification actions");
                }
            }
            Operation::Cancel(id) if !valid_id(id) => return Err("Invalid notification ID"),
            Operation::SetChannel(channel)
                if !valid_id(&channel.id)
                    || !valid_text(&channel.name, 128)
                    || channel.name.trim().is_empty()
                    || !valid_text(&channel.description, 512) =>
            {
                return Err("Invalid channel");
            }
            Operation::SubscribePush {
                application_server_key,
            } if application_server_key.len() != 87
                || !application_server_key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)) =>
            {
                return Err("Expected an unpadded base64url P-256 application server key");
            }
            _ => {}
        }
        Ok(())
    }
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

pub(crate) fn valid_route(route: &str) -> bool {
    route.is_empty()
        || (route.starts_with('/')
            && !route.starts_with("//")
            && route.len() <= 512
            && route
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/-_.~?=&#+".contains(&b))
            && !route
                .split(['/', '?', '#'])
                .any(|part| part == ".." || part == "."))
}

fn valid_text(text: &str, max: usize) -> bool {
    text.len() <= max && !text.contains('\0')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationState {
    Pending,
    Delivered,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub state: NotificationState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activation {
    pub id: String,
    /// None when the body of the notification was opened.
    pub action: Option<String>,
    pub route: String,
    pub payload: String,
}

/// Filters short-lived replays of the same OS activation, including at cold start.
/// A different action, route or payload remains a distinct delivery.
#[derive(Default)]
pub struct ActivationGate {
    recent: VecDeque<(Duration, Activation)>,
}

impl ActivationGate {
    pub fn accept(&mut self, now: Duration, activation: &Activation) -> bool {
        self.recent
            .retain(|(at, _)| now.saturating_sub(*at) < Duration::from_secs(2));
        if self.recent.iter().any(|(_, seen)| activation == seen) {
            return false;
        }
        if self.recent.len() == 32 {
            self.recent.pop_front();
        }
        self.recent.push_back((now, activation.clone()));
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    Unsupported,
    MissingIdentity,
    PermissionDenied,
    Invalid,
    Platform,
    Busy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PushSubscription {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotificationEvent {
    Capabilities(Capabilities),
    Permission(Permission),
    Posted {
        id: String,
        state: NotificationState,
    },
    Cancelled(String),
    Cleared,
    Inventory(Vec<Entry>),
    ChannelChanged(String),
    BadgeChanged(u32),
    Activated(Activation),
    Dismissed(String),
    PushSubscription(Option<PushSubscription>),
    /// Hex-encoded APNs device token returned by Apple registration.
    ApplePushToken(Option<String>),
    Error {
        kind: ErrorKind,
        message: String,
    },
}
