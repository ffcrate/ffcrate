//! Video playback and extraction of still frames.
#![no_std]
extern crate alloc;

use alloc::{string::ToString, vec};
pub use ffcrate_playback::{
    Control, MediaMetadata, Output, Playback, PlaybackOptions, PlayerStatus, Source,
};
use ffcrate_system::{Operation, Request};
pub type Player = ffcrate_playback::Player<true>;

mod subtitles;
pub use subtitles::{Cue, SubtitleError, Subtitles};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ThumbnailOptions {
    pub time_ms: u64,
    pub max_width: u32,
    pub max_height: u32,
}

impl ThumbnailOptions {
    pub fn generate(self, action: u64, source: &Source) -> Request {
        Request::new(
            action,
            Operation::Thumbnail,
            vec![
                source.locator().into(),
                self.time_ms.to_string(),
                self.max_width.clamp(1, 4_096).to_string(),
                self.max_height.clamp(1, 4_096).to_string(),
            ],
        )
    }
}
