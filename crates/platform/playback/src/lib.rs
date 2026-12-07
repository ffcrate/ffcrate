//! Shared request transport for independent audio and video packages.
#![no_std]
extern crate alloc;

use alloc::{
    string::{String, ToString},
    vec,
};
use ffcrate_system::{Operation, Reply, Request, Status};
pub use ffcrate_system::{Output, Source};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlaybackOptions {
    pub autoplay: bool,
    pub looping: bool,
    pub muted: bool,
    /// Restore the playhead when the underlying source or player is replaced.
    pub resume_at_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Player<const VIDEO: bool>(u64);

impl<const VIDEO: bool> Player<VIDEO> {
    pub const fn new(id: u64) -> Self {
        Self(id)
    }
    pub const fn id(self) -> u64 {
        self.0
    }

    pub fn open(self, action: u64, source: &Source, options: PlaybackOptions) -> Request {
        self.attach(action, source, options, false)
    }

    fn attach(
        self,
        action: u64,
        source: &Source,
        options: PlaybackOptions,
        inline: bool,
    ) -> Request {
        Request::new(
            action,
            Operation::PlayerOpen,
            vec![
                self.0.to_string(),
                if VIDEO { "video" } else { "audio" }.into(),
                source.locator().to_string(),
                flag(options.autoplay),
                flag(options.looping),
                flag(options.muted),
                options
                    .resume_at_ms
                    .map(|time| time.min(i64::MAX as u64).to_string())
                    .unwrap_or_default(),
                if inline { "inline" } else { "" }.into(),
            ],
        )
    }

    pub fn control(self, action: u64, control: Control) -> Request {
        let (command, value) = match control {
            Control::Play => ("play", String::new()),
            Control::Pause => ("pause", String::new()),
            Control::SeekMillis(value) => ("seek", value.to_string()),
            Control::Volume(value) => ("volume", bounded_float(value, 0.0, 1.0, 1.0)),
            Control::Rate(value) => ("rate", bounded_float(value, 0.25, 4.0, 1.0)),
            Control::Loop(value) => ("loop", flag(value)),
            Control::Muted(value) => ("mute", flag(value)),
        };
        Request::new(
            action,
            Operation::PlayerControl,
            vec![self.0.to_string(), command.into(), value],
        )
    }

    pub fn status(self, action: u64) -> Request {
        Request::new(action, Operation::PlayerStatus, vec![self.0.to_string()])
    }

    pub fn close(self, action: u64) -> Request {
        Request::new(action, Operation::PlayerClose, vec![self.0.to_string()])
    }

    /// Publish this player's media session and bind the OS transport controls.
    pub fn media_session(self, action: u64, metadata: Option<&MediaMetadata>) -> Request {
        let mut fields = vec![
            self.0.to_string(),
            "media_session".into(),
            flag(metadata.is_some()),
        ];
        if let Some(metadata) = metadata {
            fields.extend([
                bounded(&metadata.title),
                bounded(&metadata.artist),
                bounded(&metadata.album),
            ]);
        }
        Request::new(action, Operation::PlayerControl, fields)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
}

fn bounded(text: &str) -> String {
    text.chars()
        .filter(|ch| !ch.is_control())
        .take(512)
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Play,
    Pause,
    SeekMillis(u64),
    Volume(f32),
    Rate(f32),
    Loop(bool),
    Muted(bool),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Playback {
    Loading,
    Ready,
    Playing,
    Paused,
    Ended,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerStatus {
    pub playback: Playback,
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
    pub buffered_ms: Option<u64>,
}

impl PlayerStatus {
    pub fn from_reply(reply: &Reply) -> Option<Self> {
        if reply.status != Status::Ready {
            return None;
        }
        let [state, position, duration, buffered] = reply.fields() else {
            return None;
        };
        let playback = match state.as_str() {
            "loading" => Playback::Loading,
            "ready" => Playback::Ready,
            "playing" => Playback::Playing,
            "paused" => Playback::Paused,
            "ended" => Playback::Ended,
            "failed" => Playback::Failed,
            _ => return None,
        };
        Some(Self {
            playback,
            position_ms: position.parse().ok()?,
            duration_ms: duration.parse().ok(),
            buffered_ms: buffered.parse().ok(),
        })
    }
}

impl Player<true> {
    /// Attach the player to the matching inline surface in the current window.
    pub fn open_inline(self, action: u64, source: &Source, options: PlaybackOptions) -> Request {
        self.attach(action, source, options, true)
    }

    pub fn fullscreen(self, action: u64, enabled: bool) -> Request {
        Request::new(
            action,
            Operation::PlayerControl,
            vec![self.0.to_string(), "fullscreen".into(), flag(enabled)],
        )
    }

    pub fn picture_in_picture(self, action: u64, enabled: bool) -> Request {
        Request::new(
            action,
            Operation::PlayerControl,
            vec![self.0.to_string(), "pip".into(), flag(enabled)],
        )
    }

    /// Select a built-in subtitle track by language. Passing `None` disables subtitles.
    pub fn subtitle_language(self, action: u64, language: Option<&str>) -> Request {
        Request::new(
            action,
            Operation::PlayerControl,
            vec![
                self.0.to_string(),
                "subtitle_language".into(),
                language.unwrap_or_default().chars().take(35).collect(),
            ],
        )
    }

    /// Attach an external WebVTT track on hosts with native WebVTT support.
    /// The video crate also exposes an independent WebVTT parser for application-rendered subtitles.
    pub fn web_vtt(
        self,
        action: u64,
        source: Option<&Source>,
        language: &str,
        label: &str,
    ) -> Request {
        Request::new(
            action,
            Operation::PlayerControl,
            vec![
                self.0.to_string(),
                "web_vtt".into(),
                source.map_or("", Source::locator).into(),
                bounded(language),
                bounded(label),
            ],
        )
    }
}
fn flag(value: bool) -> String {
    if value { "1" } else { "0" }.into()
}

fn bounded_float(value: f32, min: f32, max: f32, default: f32) -> String {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        default
    }
    .to_string()
}
