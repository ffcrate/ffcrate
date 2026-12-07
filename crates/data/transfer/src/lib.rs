//! Resumable downloads with durable checkpoints and verified publication.
#[cfg(not(target_arch = "wasm32"))]
mod queue;
pub mod upload;

#[cfg(not(target_arch = "wasm32"))]
pub use ffcrate_network::Availability as Connectivity;
use ffcrate_system::{Operation, Reply, Request, wire};
#[cfg(not(target_arch = "wasm32"))]
pub use queue::background::{
    BackgroundCommand, BackgroundDownload, BackgroundStatus, BackgroundTransport,
};
#[cfg(not(target_arch = "wasm32"))]
pub use queue::{Drain, Queue};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Download {
    pub id: u64,
    pub source: String,
    pub name: String,
    pub sha256: [u8; 32],
    pub limit: u64,
    pub chunk: u32,
}

impl Download {
    pub fn new(
        id: u64,
        source: impl Into<String>,
        name: impl Into<String>,
        sha256: [u8; 32],
        limit: u64,
    ) -> Option<Self> {
        let value = Self {
            id,
            source: source.into(),
            name: name.into(),
            sha256,
            limit,
            chunk: 512 * 1024,
        };
        value.valid().then_some(value)
    }

    fn valid(&self) -> bool {
        self.id != 0
            && (1..=16 * 1024 * 1024 * 1024_u64).contains(&self.limit)
            && (1..=4 * 1024 * 1024_u32).contains(&self.chunk)
            && !self.source.is_empty()
            && self.source.len() <= 4096
            && !self.source.chars().any(char::is_control)
            && !self.name.is_empty()
            && self.name.len() <= 160
            && !self.name.starts_with('.')
            && !self.name.ends_with(['.', ' '])
            && !self
                .name
                .contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
            && !self.name.chars().any(char::is_control)
    }

    pub fn chunk_size(mut self, bytes: u32) -> Self {
        self.chunk = bytes.clamp(1, 4 * 1024 * 1024);
        self
    }

    fn fields(&self) -> Vec<String> {
        vec![
            self.id.to_string(),
            self.source.clone(),
            self.name.clone(),
            wire::hex(&self.sha256),
            self.limit.to_string(),
            self.chunk.to_string(),
        ]
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn parse(fields: &[String]) -> Option<Self> {
        let [id, source, name, digest, limit, chunk] = fields else {
            return None;
        };
        let value = Self {
            id: id.parse().ok()?,
            source: source.clone(),
            name: name.clone(),
            sha256: wire::unhex(digest)?.try_into().ok()?,
            limit: limit.parse().ok()?,
            chunk: chunk.parse().ok()?,
        };
        value.valid().then_some(value)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Queued,
    Paused,
    Cancelled,
    Failed,
    Complete,
}
impl State {
    fn name(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Paused => "paused",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
            Self::Complete => "complete",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "queued" => Self::Queued,
            "paused" => Self::Paused,
            "cancelled" => Self::Cancelled,
            "failed" => Self::Failed,
            "complete" => Self::Complete,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Progress {
    pub id: u64,
    pub state: State,
    pub received: u64,
    pub total: Option<u64>,
    pub locator: Option<String>,
    pub error: Option<String>,
}

impl Progress {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != ffcrate_system::Status::Ready {
            return None;
        }
        let [id, state, received, total, locator, error] = reply.fields() else {
            return None;
        };
        Some(Self {
            id: id.parse().ok()?,
            state: State::parse(state)?,
            received: received.parse().ok()?,
            total: total.parse().ok(),
            locator: (!locator.is_empty()).then(|| locator.clone()),
            error: (!error.is_empty()).then(|| error.clone()),
        })
    }

    pub fn reply(&self) -> Reply {
        Reply::ready(vec![
            self.id.to_string(),
            self.state.name().into(),
            self.received.to_string(),
            self.total
                .map(|value| value.to_string())
                .unwrap_or_default(),
            self.locator.clone().unwrap_or_default(),
            self.error.clone().unwrap_or_default(),
        ])
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Control {
    Inspect,
    Advance,
    Pause,
    Resume,
    Cancel,
}

impl Control {
    fn name(self) -> &'static str {
        match self {
            Self::Inspect => "inspect",
            Self::Advance => "advance",
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Cancel => "cancel",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Client(String);

impl Client {
    pub fn new(namespace: impl Into<String>) -> Option<Self> {
        let namespace = namespace.into();
        valid_namespace(&namespace).then_some(Self(namespace))
    }

    pub fn enqueue(&self, action: u64, download: &Download) -> Request {
        self.enqueue_with(action, "enqueue", download)
    }

    /// Submit an HTTPS download to the host's OS-owned queue. Use the same controls
    /// to inspect its progress, pause, resume, cancel, and obtain the verified file.
    pub fn enqueue_background(&self, action: u64, download: &Download) -> Request {
        self.enqueue_with(action, "enqueue_background", download)
    }

    fn enqueue_with(&self, action: u64, verb: &str, download: &Download) -> Request {
        let mut fields = vec![self.0.clone(), verb.into()];
        fields.extend(download.fields());
        Request::new(action, Operation::Transfer, fields)
    }

    pub fn control(&self, action: u64, id: u64, control: Control) -> Request {
        Request::new(
            action,
            Operation::Transfer,
            vec![self.0.clone(), control.name().into(), id.to_string()],
        )
    }
}

#[doc(hidden)]
pub fn valid_namespace(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && !value.starts_with('.')
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._".contains(&byte))
}
