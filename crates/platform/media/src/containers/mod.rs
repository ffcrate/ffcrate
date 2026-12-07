//! Portable byte-level media containers. Codecs keep their own platform adapter.

mod ogg;
mod webm;
pub use ogg::{OggOpus, OpusPacket, opus_samples};
pub use webm::{Kind, Packet, Track, WebM};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FormatError {
    Invalid,
    Truncated,
    Checksum,
    Unsupported,
    Limit,
}

impl core::fmt::Display for FormatError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid media container",
            Self::Truncated => "truncated media container",
            Self::Checksum => "media checksum mismatch",
            Self::Unsupported => "unsupported media format feature",
            Self::Limit => "media size exceeds its bound",
        })
    }
}

impl core::error::Error for FormatError {}
