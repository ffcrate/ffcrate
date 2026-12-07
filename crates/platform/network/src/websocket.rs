//! WebSocket messages through the browser or a system WebSocket implementation.

use ffcrate_system::{Operation, Reply, Request, Status, wire};

const MAX: usize = 48 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WebSocketUrl(String);

impl WebSocketUrl {
    pub fn parse(url: impl Into<String>) -> Option<Self> {
        let url = url.into();
        let (scheme, address) = url.split_once("://")?;
        let authority = address.split(['/', '?']).next()?;
        let host = if let Some(address) = authority.strip_prefix('[') {
            let (host, rest) = address.split_once(']')?;
            host.parse::<std::net::Ipv6Addr>().ok()?;
            if !rest.is_empty() {
                rest.strip_prefix(':')?
                    .parse::<u16>()
                    .ok()
                    .filter(|port| *port > 0)?;
            }
            &authority[..host.len() + 2]
        } else {
            let (host, port) = authority
                .split_once(':')
                .map_or((authority, None), |(host, port)| (host, Some(port)));
            if let Some(port) = port {
                port.parse::<u16>().ok().filter(|port| *port > 0)?;
            }
            if !host.split('.').all(|label| {
                !label.is_empty()
                    && label
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            }) {
                return None;
            }
            host
        };
        let valid = url.len() <= 4096
            && !url.contains(['#', '\\', '@'])
            && !url.chars().any(|ch| ch.is_control() || ch.is_whitespace())
            && (scheme == "wss"
                || (scheme == "ws" && matches!(host, "localhost" | "127.0.0.1" | "[::1]")));
        valid.then_some(Self(url))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WebSocket(pub u64);

impl WebSocket {
    pub fn open(self, action: u64, url: &WebSocketUrl) -> Request {
        self.request(action, "open", url.as_str().into())
    }
    pub fn send_text(self, action: u64, value: &str) -> Option<Request> {
        (value.len() <= MAX).then(|| self.request(action, "text", value.into()))
    }
    pub fn send_binary(self, action: u64, value: &[u8]) -> Option<Request> {
        (value.len() <= MAX).then(|| self.request(action, "binary", wire::hex(value)))
    }
    pub fn close(self, action: u64) -> Request {
        self.request(action, "close", String::new())
    }
    fn request(self, action: u64, verb: &str, value: String) -> Request {
        Request::new(
            action,
            Operation::WebSocket,
            vec![verb.into(), self.0.to_string(), value],
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WebSocketEvent {
    Open(WebSocket),
    Text(WebSocket, String),
    Binary(WebSocket, Vec<u8>),
    Closed {
        socket: WebSocket,
        code: u16,
        reason: String,
    },
}

impl WebSocketEvent {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != Status::Ready {
            return None;
        }
        let [kind, socket, data @ ..] = reply.fields() else {
            return None;
        };
        let socket = WebSocket(socket.parse().ok()?);
        match (kind.as_str(), data) {
            ("open", []) => Some(Self::Open(socket)),
            ("text", [text]) if text.len() <= MAX => Some(Self::Text(socket, text.clone())),
            ("binary", [hex]) if hex.len() <= MAX * 2 => {
                Some(Self::Binary(socket, wire::unhex(hex)?))
            }
            ("closed", [code, reason]) => Some(Self::Closed {
                socket,
                code: code.parse().ok()?,
                reason: reason.clone(),
            }),
            _ => None,
        }
    }
}
