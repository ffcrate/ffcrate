use crate::{Operation, Reply, Request, device::ready};
use alloc::{
    string::{String, ToString},
    vec,
    vec::Vec,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brightness(pub f32);

impl Brightness {
    pub fn read(action: u64) -> Request {
        command(action, Operation::Brightness, "read")
    }
    pub fn set(self, action: u64) -> Option<Request> {
        (0.0..=1.0).contains(&self.0).then(|| {
            Request::new(
                action,
                Operation::Brightness,
                vec!["set".into(), self.0.to_string()],
            )
        })
    }
    /// Restore the system-controlled brightness of this window where available.
    pub fn restore(action: u64) -> Request {
        command(action, Operation::Brightness, "restore")
    }
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [value] = ready(reply)? else { return None };
        let value = value.parse().ok()?;
        (0.0..=1.0).contains(&value).then_some(Self(value))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cellular {
    pub radio: Option<String>,
    pub network_country: Option<String>,
    pub roaming: Option<bool>,
}

impl Cellular {
    pub fn read(action: u64) -> Request {
        Request::new(action, Operation::Cellular, Vec::new())
    }
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [radio, country, roaming] = ready(reply)? else {
            return None;
        };
        Some(Self {
            radio: (!radio.is_empty()).then(|| radio.clone()),
            network_country: (!country.is_empty()).then(|| country.clone()),
            roaming: match roaming.as_str() {
                "1" => Some(true),
                "0" => Some(false),
                _ => None,
            },
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Steps {
    pub count: u64,
    pub since_unix_ms: Option<u64>,
}

impl Steps {
    pub fn since(action: u64, unix_ms: u64) -> Request {
        Request::new(action, Operation::Pedometer, vec![unix_ms.to_string()])
    }
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [count, from] = ready(reply)? else {
            return None;
        };
        Some(Self {
            count: count.parse().ok()?,
            since_unix_ms: from.parse().ok(),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AgeRange {
    Shared {
        lower: Option<u8>,
        upper: Option<u8>,
    },
    Declined,
}

impl AgeRange {
    pub fn request(action: u64, gates: &[u8]) -> Option<Request> {
        if gates.is_empty()
            || gates.len() > 3
            || gates.contains(&0)
            || gates.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return None;
        }
        Some(Request::new(
            action,
            Operation::AgeRange,
            gates.iter().map(ToString::to_string).collect(),
        ))
    }
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        match ready(reply)? {
            [status] if status == "declined" => Some(Self::Declined),
            [status, lower, upper] if status == "shared" => {
                let lower = if lower.is_empty() {
                    None
                } else {
                    Some(lower.parse().ok()?)
                };
                let upper = if upper.is_empty() {
                    None
                } else {
                    Some(upper.parse().ok()?)
                };
                if matches!((lower, upper), (Some(low), Some(high)) if low > high) {
                    return None;
                }
                Some(Self::Shared { lower, upper })
            }
            _ => None,
        }
    }
}

/// Apple App Attest material. The application backend verifies the result against its challenge.
pub struct AppIntegrity;
impl AppIntegrity {
    pub fn key(action: u64) -> Request {
        command(action, Operation::AppIntegrity, "key")
    }
    pub fn attest(action: u64, key_id: &str, client_data_hash: [u8; 32]) -> Option<Request> {
        Self::with_hash(action, "attest", key_id, client_data_hash)
    }
    pub fn assertion(action: u64, key_id: &str, client_data_hash: [u8; 32]) -> Option<Request> {
        Self::with_hash(action, "assertion", key_id, client_data_hash)
    }
    fn with_hash(action: u64, verb: &str, key_id: &str, hash: [u8; 32]) -> Option<Request> {
        if key_id.is_empty() || key_id.len() > 512 || key_id.chars().any(char::is_control) {
            return None;
        }
        let hash = crate::wire::hex(&hash);
        Some(Request::new(
            action,
            Operation::AppIntegrity,
            vec![verb.into(), key_id.into(), hash],
        ))
    }
    /// Key identifier or base64-encoded App Attest response, according to the operation.
    pub fn from_reply(reply: &Reply) -> Option<&str> {
        let [value] = ready(reply)? else { return None };
        (!value.is_empty()).then_some(value)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrackingTransparency {
    NotDetermined,
    Restricted,
    Denied,
    Authorized,
}
impl TrackingTransparency {
    pub fn read(action: u64) -> Request {
        command(action, Operation::TrackingTransparency, "read")
    }
    pub fn request(action: u64) -> Request {
        command(action, Operation::TrackingTransparency, "request")
    }
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [value] = ready(reply)? else { return None };
        match value.as_str() {
            "not-determined" => Some(Self::NotDetermined),
            "restricted" => Some(Self::Restricted),
            "denied" => Some(Self::Denied),
            "authorized" => Some(Self::Authorized),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Haptic {
    Selection,
    LightImpact,
    MediumImpact,
    HeavyImpact,
    Success,
    Warning,
    Error,
}
impl Haptic {
    pub fn play(self, action: u64) -> Request {
        let kind = match self {
            Self::Selection => "selection",
            Self::LightImpact => "light",
            Self::MediumImpact => "medium",
            Self::HeavyImpact => "heavy",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Error => "error",
        };
        command(action, Operation::Haptics, kind)
    }
}

fn command(action: u64, op: Operation, verb: &str) -> Request {
    Request::new(action, op, vec![verb.into()])
}
