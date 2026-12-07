//! Durable uploads to resources allocated by an application's server.

use crate::{Control, State, valid_namespace};
use ffcrate_system::{Operation, Reply, Request, Source, Status};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Upload {
    pub(crate) id: u64,
    pub(crate) resource: String,
    pub(crate) source: String,
    pub(crate) limit: u64,
    pub(crate) chunk: u32,
}

impl Upload {
    pub fn new(id: u64, resource: impl Into<String>, source: &Source, limit: u64) -> Option<Self> {
        let job = Self {
            id,
            resource: resource.into(),
            source: source.locator().into(),
            limit,
            chunk: 1024 * 1024,
        };
        job.valid().then_some(job)
    }
    pub fn chunk_size(mut self, bytes: u32) -> Self {
        self.chunk = bytes.clamp(1, 8 * 1024 * 1024);
        self
    }
    fn fields(&self) -> Vec<String> {
        vec![
            self.id.to_string(),
            self.resource.clone(),
            self.source.clone(),
            self.limit.to_string(),
            self.chunk.to_string(),
        ]
    }
    fn valid(&self) -> bool {
        let host = self
            .resource
            .strip_prefix("https://")
            .and_then(|value| value.split(['/', '?']).next());
        self.id != 0
            && self.limit != 0
            && self.chunk != 0
            && self.chunk <= 8 * 1024 * 1024
            && host.is_some_and(|host| !host.is_empty() && !host.contains(['@', '%']))
            && self.resource.len() <= 4096
            && !self.resource.contains(['#', '\\'])
            && !self
                .resource
                .chars()
                .any(|ch| ch.is_control() || ch.is_whitespace())
            && !self.source.is_empty()
            && self.source.len() <= 4096
            && !self.source.contains('\0')
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UploadProgress {
    pub id: u64,
    pub state: State,
    pub sent: u64,
    pub total: u64,
}

impl UploadProgress {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != Status::Ready {
            return None;
        }
        let [id, state, sent, total] = reply.fields() else {
            return None;
        };
        let sent = sent.parse().ok()?;
        let total = total.parse().ok()?;
        (sent <= total).then_some(Self {
            id: id.parse().ok()?,
            state: State::parse(state)?,
            sent,
            total,
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn reply(self) -> Reply {
        Reply::ready(vec![
            self.id.to_string(),
            self.state.name().into(),
            self.sent.to_string(),
            self.total.to_string(),
        ])
    }
}

#[derive(Clone, Debug)]
pub struct UploadClient(String);

impl UploadClient {
    pub fn new(namespace: impl Into<String>) -> Option<Self> {
        let namespace = namespace.into();
        valid_namespace(&namespace).then_some(Self(namespace))
    }
    pub fn enqueue(&self, action: u64, upload: &Upload) -> Request {
        self.enqueue_with(action, upload, "enqueue")
    }

    /// Hand off consecutive chunks to the operating system where a background
    /// upload transport is available.
    pub fn enqueue_background(&self, action: u64, upload: &Upload) -> Request {
        self.enqueue_with(action, upload, "enqueue_background")
    }

    /// Upload through Windows Background Intelligent Transfer Service. The
    /// resource must accept the BITS upload protocol.
    pub fn enqueue_bits(&self, action: u64, upload: &Upload) -> Request {
        self.enqueue_with(action, upload, "enqueue_bits")
    }

    fn enqueue_with(&self, action: u64, upload: &Upload, verb: &str) -> Request {
        let mut fields = vec![self.0.clone(), verb.into()];
        fields.extend(upload.fields());
        Request::new(action, Operation::Upload, fields)
    }
    pub fn control(&self, action: u64, id: u64, control: Control) -> Request {
        Request::new(
            action,
            Operation::Upload,
            vec![self.0.clone(), control.name().into(), id.to_string()],
        )
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod queue;
#[cfg(not(target_arch = "wasm32"))]
pub use queue::UploadQueue;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackgroundCommand {
    Inspect,
    Ensure,
    Pause,
    Cancel,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BackgroundStatus {
    Missing,
    Pending(u64),
    Complete,
    Failed(u64, String),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackgroundProtocol {
    Tus,
    Bits,
}

pub struct BackgroundUpload<'a> {
    pub token: String,
    pub url: &'a str,
    pub stage: std::path::PathBuf,
    pub total: u64,
    pub confirmed: u64,
    pub chunk: u32,
    pub protocol: BackgroundProtocol,
}

pub trait BackgroundTransport {
    fn supports(&self, protocol: BackgroundProtocol) -> bool {
        protocol == BackgroundProtocol::Tus
    }

    fn apply(
        &self,
        job: &BackgroundUpload<'_>,
        command: BackgroundCommand,
    ) -> std::io::Result<BackgroundStatus>;

    /// Release a completed OS job after its terminal state is durable locally.
    fn acknowledge(&self, _job: &BackgroundUpload<'_>) -> std::io::Result<()> {
        Ok(())
    }
}
