//! Media tracks shared by capture, recording, preview and real-time transport.
#![no_std]
extern crate alloc;

use alloc::{
    string::{String, ToString},
    vec,
    vec::Vec,
};
use ffcrate_system::{Operation, Reply, Request, Status, wire};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Facing {
    Front,
    Back,
}

impl Facing {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Back => "back",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Input {
    Microphone,
    Camera { microphone: bool, facing: Facing },
    Display { system_audio: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecordingFormat {
    WavPcm,
    OggOpus,
    WebmOpus,
    WebmVp8,
    WebmVp9,
    Mp4H264,
    QuickTimeH264,
    QuickTimeHevc,
}

impl RecordingFormat {
    pub const fn name(self) -> &'static str {
        match self {
            Self::WavPcm => "wav-pcm",
            Self::OggOpus => "ogg-opus",
            Self::WebmOpus => "webm-opus",
            Self::WebmVp8 => "webm-vp8",
            Self::WebmVp9 => "webm-vp9",
            Self::Mp4H264 => "mp4-h264",
            Self::QuickTimeH264 => "mov-h264",
            Self::QuickTimeHevc => "mov-hevc",
        }
    }

    pub fn from_reply(reply: &Reply) -> Option<Vec<Self>> {
        if reply.status != Status::Ready {
            return None;
        }
        let (kind, formats) = reply.fields().split_first()?;
        if kind != "recording_formats" {
            return None;
        }
        let supported = [
            Self::WavPcm,
            Self::OggOpus,
            Self::WebmOpus,
            Self::WebmVp8,
            Self::WebmVp9,
            Self::Mp4H264,
            Self::QuickTimeH264,
            Self::QuickTimeHevc,
        ];
        Some(
            supported
                .into_iter()
                .filter(|format| formats.iter().any(|name| name == format.name()))
                .collect(),
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Stream(pub u64);

impl Stream {
    pub fn capture(self, action: u64, input: Input) -> Request {
        let fields = match input {
            Input::Microphone => vec!["microphone".into()],
            Input::Camera { microphone, facing } => vec![
                "camera".into(),
                u8::from(microphone).to_string(),
                facing.name().into(),
            ],
            Input::Display { system_audio } => {
                vec!["display".into(), u8::from(system_audio).to_string()]
            }
        };
        self.request(action, "capture", fields)
    }
    pub fn preview(self, action: u64) -> Request {
        self.request(action, "preview", vec![])
    }
    pub fn frame(self, action: u64, width: u16, height: u16) -> Request {
        self.request(
            action,
            "frame",
            vec![
                width.clamp(1, 4096).to_string(),
                height.clamp(1, 4096).to_string(),
            ],
        )
    }
    /// Observe presentation timestamps. Pull the latest image with frame when needed,
    /// avoiding a queue of older decoded frames when processing is slower than capture.
    pub fn observe_video(self, action: u64, max_fps: u8) -> Request {
        self.request(action, "video", vec![max_fps.clamp(1, 60).to_string()])
    }
    pub fn stop_video(self, action: u64) -> Request {
        self.request(action, "stop_video", vec![])
    }
    pub fn observe_pcm(self, action: u64) -> Request {
        self.request(action, "pcm", vec![])
    }
    pub fn stop_pcm(self, action: u64) -> Request {
        self.request(action, "stop_pcm", vec![])
    }
    pub fn record(self, action: u64) -> Request {
        self.request(action, "record", vec![])
    }
    /// Ask the initialized source which recording encoders and containers it can use.
    pub fn recording_formats(self, action: u64) -> Request {
        self.request(action, "recording_formats", vec![])
    }
    /// Select a recording format. Hosts reject unsupported combinations.
    pub fn record_as(self, action: u64, format: RecordingFormat) -> Request {
        self.request(action, "record", vec![format.name().into()])
    }
    pub fn finish_recording(self, action: u64) -> Request {
        self.request(action, "finish_recording", vec![])
    }
    pub fn set_audio_enabled(self, action: u64, enabled: bool) -> Request {
        self.request(action, "audio", vec![u8::from(enabled).to_string()])
    }
    pub fn close(self, action: u64) -> Request {
        self.request(action, "close", vec![])
    }

    fn request(self, action: u64, verb: &str, values: Vec<String>) -> Request {
        let mut fields = vec![verb.into(), self.0.to_string()];
        fields.extend(values);
        Request::new(action, Operation::MediaStream, fields)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoFrame {
    pub stream: Stream,
    pub sequence: u64,
    pub timestamp_seconds: f64,
    pub width: u32,
    pub height: u32,
}

impl VideoFrame {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != Status::Ready {
            return None;
        }
        let [kind, id, sequence, timestamp, width, height] = reply.fields() else {
            return None;
        };
        if kind != "video_frame" {
            return None;
        }
        let timestamp_seconds = timestamp
            .parse::<f64>()
            .ok()
            .filter(|time| time.is_finite() && *time >= 0.0)?;
        Some(Self {
            stream: Stream(id.parse().ok()?),
            sequence: sequence.parse().ok()?,
            timestamp_seconds,
            width: width.parse().ok()?,
            height: height.parse().ok()?,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pcm {
    pub stream: Stream,
    pub sample_rate: u32,
    pub sequence: u64,
    /// Signed mono samples, with the full `i16` range representing [-1, 1].
    pub samples: Vec<i16>,
}

impl Pcm {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != Status::Ready {
            return None;
        }
        let [kind, id, rate, sequence, bytes] = reply.fields() else {
            return None;
        };
        if kind != "pcm" || bytes.len() > 64 * 1024 || bytes.len() % 4 != 0 {
            return None;
        }
        let rate = rate
            .parse::<u32>()
            .ok()
            .filter(|rate| (1_000..=384_000).contains(rate))?;
        let bytes = wire::unhex(bytes)?;
        Some(Self {
            stream: Stream(id.parse().ok()?),
            sample_rate: rate,
            sequence: sequence.parse().ok()?,
            samples: bytes
                .chunks_exact(2)
                .map(|p| i16::from_le_bytes([p[0], p[1]]))
                .collect(),
        })
    }
}
