//! Audio playback and microphone recording.
#![no_std]
extern crate alloc;

use alloc::{string::ToString, vec};
pub use ffcrate_playback::{
    Control, MediaMetadata, Output, Playback, PlaybackOptions, PlayerStatus, Source,
};
use ffcrate_system::{Operation, Request};
pub type Player = ffcrate_playback::Player<false>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Recording {
    Start,
    Stop,
    Cancel,
}

pub fn record(action: u64, recorder: u64, operation: Recording) -> Request {
    let command = match operation {
        Recording::Start => "start",
        Recording::Stop => "stop",
        Recording::Cancel => "cancel",
    };
    Request::new(
        action,
        Operation::Record,
        vec![recorder.to_string(), command.into()],
    )
}
