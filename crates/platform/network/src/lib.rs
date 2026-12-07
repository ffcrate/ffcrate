//! Network path, Internet validation, and an independent endpoint probe.
use ffcrate_system::{Operation, Reply, Request, Status};
#[cfg(any(feature = "graphql", windows, test))]
mod graphql;
#[cfg(not(target_arch = "wasm32"))]
pub mod sockets;
pub mod websocket;
#[cfg(any(feature = "graphql", windows, test))]
#[doc(hidden)]
pub use graphql::graphql_ready;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Availability {
    Unknown,
    No,
    Yes,
}

impl Availability {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "" => Some(Self::Unknown),
            "0" => Some(Self::No),
            "1" => Some(Self::Yes),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Interface {
    Unknown,
    WiFi,
    Ethernet,
    Cellular,
    Bluetooth,
    Vpn,
    Other,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Snapshot {
    pub connected: Availability,
    pub internet: Availability,
    pub metered: Availability,
    pub constrained: Availability,
    pub interface: Interface,
}

impl Snapshot {
    pub fn read(action: u64) -> Request {
        request(action, Operation::Network)
    }

    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [connected, internet, metered, constrained, interface] = ready(reply)? else {
            return None;
        };
        Some(Self {
            connected: Availability::parse(connected)?,
            internet: Availability::parse(internet)?,
            metered: Availability::parse(metered)?,
            constrained: Availability::parse(constrained)?,
            interface: match interface.as_str() {
                "" => Interface::Unknown,
                "wifi" => Interface::WiFi,
                "ethernet" => Interface::Ethernet,
                "cellular" => Interface::Cellular,
                "bluetooth" => Interface::Bluetooth,
                "vpn" => Interface::Vpn,
                _ => Interface::Other,
            },
        })
    }
}

/// One subscription per window. Emits a snapshot immediately and whenever it changes.
pub fn subscribe(action: u64) -> Request {
    request(action, Operation::NetworkWatch)
}
pub fn unsubscribe(action: u64) -> Request {
    request(action, Operation::NetworkStop)
}

fn request(action: u64, op: Operation) -> Request {
    Request::new(action, op, Vec::new())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Endpoint(String);

impl Endpoint {
    pub fn https(value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        let rest = value.strip_prefix("https://")?;
        let authority = rest.split(['/', '?', '#']).next()?;
        if authority.is_empty()
            || authority.contains(['@', '%'])
            || value.len() > 4096
            || value.contains(['\\', '#'])
            || value
                .chars()
                .any(|ch| ch.is_control() || ch.is_whitespace())
        {
            return None;
        }
        Some(Self(value))
    }

    pub fn probe(&self, action: u64, timeout_ms: u32) -> Request {
        self.make(action, timeout_ms, "http")
    }

    /// Send a small read-only GraphQL query to an explicitly chosen endpoint.
    #[cfg(feature = "graphql")]
    pub fn graphql_probe(&self, action: u64, timeout_ms: u32) -> Request {
        self.make(action, timeout_ms, "graphql")
    }

    fn make(&self, action: u64, timeout_ms: u32, kind: &str) -> Request {
        Request::new(
            action,
            Operation::NetworkProbe,
            vec![
                self.0.clone(),
                timeout_ms.clamp(250, 30_000).to_string(),
                kind.into(),
            ],
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EndpointStatus {
    pub http_status: u16,
    pub elapsed_ms: u32,
    /// Unknown for a plain HTTP probe. Yes requires a valid GraphQL data result.
    pub graphql_ready: Availability,
}

impl EndpointStatus {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [status, elapsed, graphql] = ready(reply)? else {
            return None;
        };
        Some(Self {
            http_status: status
                .parse::<u16>()
                .ok()
                .filter(|code| (100..=599).contains(code))?,
            elapsed_ms: elapsed.parse().ok()?,
            graphql_ready: Availability::parse(graphql)?,
        })
    }
}

fn ready(reply: &Reply) -> Option<&[String]> {
    (reply.status == Status::Ready).then_some(reply.fields())
}
