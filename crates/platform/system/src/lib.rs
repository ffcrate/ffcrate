//! Device and system UI requests shared by native and web hosts.
#![no_std]

extern crate alloc;

use alloc::{format, string::String, vec::Vec};

mod application;
mod data;
mod device;
mod intent;
mod permissions;
mod resource;
#[doc(hidden)]
pub mod wire;

pub use application::*;
pub use data::{BrowserFile, random, random_from_reply};
pub use device::*;
pub use intent::*;
pub use permissions::*;
pub use resource::{Output, Source};

macro_rules! operations {
    ($($name:ident => $wire:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum Operation { $($name),+ }

        impl Operation {
            pub const fn name(self) -> &'static str {
                match self { $(Self::$name => $wire),+ }
            }

            fn parse(name: &str) -> Option<Self> {
                match name { $($wire => Some(Self::$name),)+ _ => None }
            }
        }
    };
}

operations! {
    Capabilities => "capabilities",
    Battery => "battery",
    Device => "device",
    AcquireDisplay => "display_acquire",
    ReleaseDisplay => "display_release",
    SystemBars => "system_bars",
    Orientation => "orientation",
    LaunchIntent => "intent",
    Share => "share",
    SensorStart => "sensor_start",
    SensorRead => "sensor_read",
    SensorStop => "sensor_stop",
    Location => "location",
    Splash => "splash",
    PlayerOpen => "player_open",
    PlayerControl => "player_control",
    PlayerStatus => "player_status",
    PlayerClose => "player_close",
    Camera => "camera",
    Barcodes => "barcodes",
    Record => "record",
    Thumbnail => "thumbnail",
    Vibration => "vibration",
    Random => "random",
    ImageTransform => "image_transform",
    VideoLivePhoto => "live_photo",
    BrowserFile => "browser_file",
    LivePhotoPreview => "live_photo_preview",
    LivePhotoClose => "live_photo_close",
    LocationWatch => "location_watch",
    LocationStop => "location_stop",
    Application => "application",
    Network => "network",
    NetworkWatch => "network_watch",
    NetworkStop => "network_stop",
    NetworkProbe => "network_probe",
    WebSocket => "websocket",
    MediaStream => "media_stream",
    MediaCodec => "media_codec",
    PeerConnection => "peer_connection",
    CallIntegration => "call_integration",
    RemotePush => "remote_push",
    Brightness => "brightness",
    Cellular => "cellular",
    Pedometer => "pedometer",
    AgeRange => "age_range",
    AppIntegrity => "app_integrity",
    TrackingTransparency => "tracking_transparency",
    Haptics => "haptics",
    Pdf => "pdf",
    Print => "print",
    Snapshot => "snapshot",
    BrowserBlob => "browser_blob",
    Transfer => "transfer",
    Upload => "upload",
    RecordStore => "record_store",
    ShareInbox => "share_inbox",
    Clipboard => "clipboard",
    Speech => "speech",
    LiveTranscription => "live_transcription",
    Permission => "permission",
    Lifecycle => "lifecycle",
    Contacts => "contacts",
    Calendar => "calendar",
    Composer => "composer",
    ScreenCapture => "screen_capture",
    StoreReview => "store_review",
    AppleAuthentication => "apple_authentication",
    ExitDiagnostics => "exit_diagnostics",
    GlSurface => "gl_surface",
    Widgets => "widgets",
    AppShortcuts => "app_shortcuts",
}

/// The action identifies the result in the receiving window.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Request {
    pub action: u64,
    operation: Operation,
    fields: Vec<String>,
}

impl Request {
    #[doc(hidden)]
    pub fn new(action: u64, operation: Operation, fields: Vec<String>) -> Self {
        Self {
            action,
            operation,
            fields,
        }
    }

    pub const fn operation(&self) -> Operation {
        self.operation
    }
    pub fn fields(&self) -> &[String] {
        &self.fields
    }

    pub fn capabilities(action: u64) -> Self {
        Self::new(action, Operation::Capabilities, Vec::new())
    }

    pub fn encode(&self) -> String {
        wire::packet(self.operation.name(), &self.fields)
    }

    pub fn decode(action: u64, encoded: &str) -> Option<Self> {
        let (name, fields) = wire::read(encoded)?;
        Some(Self::new(action, Operation::parse(name)?, fields))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Ready,
    Unsupported,
    PermissionDenied,
    Cancelled,
    Failed,
}

impl Status {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Unsupported => "unsupported",
            Self::PermissionDenied => "denied",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }
}

/// Typed status plus the operation's data. An unsupported capability is distinct from a denied permission.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reply {
    pub status: Status,
    fields: Vec<String>,
}

impl Reply {
    pub fn ready(fields: Vec<String>) -> Self {
        Self {
            status: Status::Ready,
            fields,
        }
    }

    pub fn error(status: Status, message: impl Into<String>) -> Self {
        Self {
            status,
            fields: alloc::vec![message.into()],
        }
    }

    pub fn unavailable(operation: Operation) -> Self {
        Self::error(
            Status::Unsupported,
            format!("{} is unavailable on this host", operation.name()),
        )
    }

    pub fn fields(&self) -> &[String] {
        &self.fields
    }

    pub fn message(&self) -> Option<&str> {
        (self.status != Status::Ready).then_some(self.fields.first()?.as_str())
    }

    pub fn supports(&self, operation: Operation) -> bool {
        self.status == Status::Ready && self.fields.iter().any(|name| name == operation.name())
    }

    pub fn encode(&self) -> String {
        wire::packet(self.status.name(), &self.fields)
    }

    pub fn decode(encoded: &str) -> Option<Self> {
        let (status, fields) = wire::read(encoded)?;
        let status = match status {
            "ready" => Status::Ready,
            "unsupported" => Status::Unsupported,
            "denied" => Status::PermissionDenied,
            "cancelled" => Status::Cancelled,
            "failed" => Status::Failed,
            _ => return None,
        };
        Some(Self { status, fields })
    }
}

/// Internal bridges accept only UTF-8 field data within these limits.
pub const MAX_PACKET_BYTES: usize = 256 * 1024;

/// First-party browser adapter for a DOM host's system requests.
pub const BROWSER_MODULE: &str = include_str!("../web/system.js");
#[doc(hidden)]
pub const BROWSER_TRANSFER_MODULE: &str = include_str!("../web/transfer.js");
#[doc(hidden)]
pub const BROWSER_SHARE_MODULE: &str = include_str!("../web/share.js");
#[doc(hidden)]
pub const BROWSER_SPEECH_MODULE: &str = include_str!("../web/speech.js");
pub const BROWSER_LIVE_TRANSCRIPTION_MODULE: &str = include_str!("../web/live-transcription.js");
pub const BROWSER_LIVE_PCM_MODULE: &str = include_str!("../web/live-pcm.js");
pub const BROWSER_WEBSOCKET_MODULE: &str = include_str!("../web/websocket.js");
pub const BROWSER_MEDIA_STREAM_MODULE: &str = include_str!("../web/media-stream.js");
pub const BROWSER_MEDIA_PCM_MODULE: &str = include_str!("../web/media-pcm.js");
pub const BROWSER_CODEC_MODULE: &str = include_str!("../web/codec.js");
pub const BROWSER_RECORDS_MODULE: &str = include_str!("../web/records.js");
pub const BROWSER_UPLOAD_MODULE: &str = include_str!("../web/upload.js");
/// Browser side of the typed GL surface adapter.
pub const BROWSER_GL_MODULE: &str = include_str!("../web/gl.js");
