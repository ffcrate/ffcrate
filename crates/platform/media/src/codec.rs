//! Access to host codec implementations for raw media and compressed packets.
use alloc::{string::ToString, vec, vec::Vec};
use ffcrate_system::{Operation, Request, Source};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VideoCodec {
    Vp8,
    Vp9,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u8,
    pub bitrate: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VideoFormat {
    pub codec: VideoCodec,
    pub width: u16,
    pub height: u16,
    pub frames_per_second: u16,
    pub bitrate: u32,
    pub alpha: bool,
}

pub struct HostCodec;
impl HostCodec {
    /// Input bytes are signed interleaved PCM16 in little endian order.
    pub fn encode_opus(action: u64, source: &Source, format: AudioFormat) -> Option<Request> {
        (matches!(
            format.sample_rate,
            8_000 | 12_000 | 16_000 | 24_000 | 48_000
        ) && (1..=2).contains(&format.channels)
            && (6_000..=512_000).contains(&format.bitrate))
        .then(|| {
            Request::new(
                action,
                Operation::MediaCodec,
                vec![
                    "opus_encode".into(),
                    source.locator().into(),
                    format.sample_rate.to_string(),
                    format.channels.to_string(),
                    format.bitrate.to_string(),
                ],
            )
        })
    }

    /// Input bytes are consecutive straight-alpha RGBA8 frames.
    pub fn encode_video(action: u64, source: &Source, format: VideoFormat) -> Option<Request> {
        if !(1..=4096).contains(&format.width)
            || !(1..=4096).contains(&format.height)
            || !(1..=120).contains(&format.frames_per_second)
            || !(10_000..=100_000_000).contains(&format.bitrate)
        {
            return None;
        }
        let codec = match format.codec {
            VideoCodec::Vp8 => "vp8",
            VideoCodec::Vp9 => "vp09.00.10.08",
        };
        Some(Request::new(
            action,
            Operation::MediaCodec,
            vec![
                "video_encode".into(),
                source.locator().into(),
                codec.into(),
                format.width.to_string(),
                format.height.to_string(),
                format.frames_per_second.to_string(),
                format.bitrate.to_string(),
                u8::from(format.alpha).to_string(),
            ],
        ))
    }

    /// Decode an FFCrate packet stream to interleaved PCM16 or RGBA8.
    pub fn decode(action: u64, packets: &Source) -> Request {
        Request::new(
            action,
            Operation::MediaCodec,
            vec!["decode".into(), packets.locator().into()],
        )
    }

    /// Decode a still or animated WebP frame to a PNG resource.
    pub fn decode_webp_frame(action: u64, source: &Source, index: u32) -> Request {
        Request::new(
            action,
            Operation::MediaCodec,
            vec![
                "webp_frame".into(),
                source.locator().into(),
                index.to_string(),
            ],
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Packet<'a> {
    pub timestamp_us: i64,
    pub duration_us: u32,
    pub keyframe: bool,
    pub bytes: &'a [u8],
    pub alpha: &'a [u8],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PacketStream<'a> {
    /// Codec identifier supplied to WebCodecs.
    pub codec: &'a str,
    /// Sample rate for audio and width for video.
    pub primary: u32,
    /// Channel count for audio and height for video.
    pub secondary: u32,
    pub description: &'a [u8],
    pub packets: Vec<Packet<'a>>,
}

impl<'a> PacketStream<'a> {
    pub fn read(mut input: &'a [u8]) -> Option<Self> {
        if input.len() > 64 * 1024 * 1024 {
            return None;
        }
        input = input.strip_prefix(b"FCP1")?;
        let codec_len = usize::from(*take(&mut input, 1)?.first()?);
        let codec = core::str::from_utf8(take(&mut input, codec_len)?).ok()?;
        if !matches!(codec, "opus" | "vp8" | "vp09.00.10.08") {
            return None;
        }
        let primary = integer(&mut input)?;
        let secondary = integer(&mut input)?;
        let description_len = integer(&mut input)? as usize;
        let description = take(&mut input, description_len)?;
        let mut packets = Vec::new();
        while !input.is_empty() {
            if packets.len() >= 65_536 {
                return None;
            }
            let timestamp_us = i64::from_le_bytes(take(&mut input, 8)?.try_into().ok()?);
            let duration_us = integer(&mut input)?;
            let flags = take(&mut input, 1)?[0];
            if flags > 1 {
                return None;
            }
            let length = integer(&mut input)? as usize;
            let alpha_length = integer(&mut input)? as usize;
            let bytes = take(&mut input, length)?;
            let alpha = take(&mut input, alpha_length)?;
            if bytes.is_empty() {
                return None;
            }
            packets.push(Packet {
                timestamp_us,
                duration_us,
                keyframe: flags == 1,
                bytes,
                alpha,
            });
        }
        Some(Self {
            codec,
            primary,
            secondary,
            description,
            packets,
        })
    }
}

fn take<'a>(input: &mut &'a [u8], size: usize) -> Option<&'a [u8]> {
    let (value, rest) = input.split_at_checked(size)?;
    *input = rest;
    Some(value)
}

fn integer(input: &mut &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(take(input, 4)?.try_into().ok()?))
}

impl PacketStream<'_> {
    /// Mux an Opus encode result as an Ogg file. Override pre-skip if the
    /// host encoder does not return the identification header.
    pub fn ogg_opus(
        &self,
        default_pre_skip: u16,
    ) -> Result<super::containers::OggOpus, super::containers::FormatError> {
        use super::containers::{FormatError, OggOpus};
        if self.codec != "opus" {
            return Err(FormatError::Unsupported);
        }
        let channels = u8::try_from(self.secondary).map_err(|_| FormatError::Invalid)?;
        let native_header = self
            .description
            .get(..19)
            .filter(|head| head.starts_with(b"OpusHead"));
        let pre_skip = native_header.map_or(default_pre_skip, |head| {
            u16::from_le_bytes([head[10], head[11]])
        });
        let stream = OggOpus::new(
            channels,
            pre_skip,
            self.packets
                .iter()
                .map(|packet| packet.bytes.to_vec())
                .collect(),
        )?;
        Ok(stream)
    }

    /// Mux a VP8 or VP9 encode result. Alpha side data is emitted as WebM
    /// BlockAdditional and the track is marked as having alpha.
    pub fn webm_video(&self) -> Result<super::containers::WebM, super::containers::FormatError> {
        use super::containers::{
            FormatError, Kind as WebMKind, Packet as WebMPacket, Track as WebMTrack, WebM,
        };
        let codec = match self.codec {
            "vp8" => "V_VP8",
            "vp09.00.10.08" => "V_VP9",
            _ => return Err(FormatError::Unsupported),
        };
        if !(1..=4096).contains(&self.primary)
            || !(1..=4096).contains(&self.secondary)
            || !self.packets.first().is_some_and(|packet| packet.keyframe)
        {
            return Err(FormatError::Invalid);
        }
        let timestamp = self.packets[0].timestamp_us;
        let mut packets = Vec::with_capacity(self.packets.len());
        let mut previous = 0;
        for packet in &self.packets {
            let time = packet
                .timestamp_us
                .checked_sub(timestamp)
                .filter(|sample| *sample >= previous)
                .ok_or(FormatError::Invalid)?;
            let additions = if packet.alpha.is_empty() {
                Vec::new()
            } else {
                vec![(1, packet.alpha.to_vec())]
            };
            let references = if packet.keyframe {
                Vec::new()
            } else {
                vec![previous - time]
            };
            packets.push(WebMPacket {
                track: 1,
                tick: time as u64,
                duration: (packet.duration_us > 0).then_some(u64::from(packet.duration_us)),
                keyframe: packet.keyframe,
                bytes: packet.bytes.to_vec(),
                additions,
                references,
                discard_padding_ns: 0,
            });
            previous = time;
        }
        Ok(WebM {
            timecode_scale_ns: 1000,
            tracks: vec![WebMTrack {
                number: 1,
                codec: codec.into(),
                private: self.description.to_vec(),
                kind: WebMKind::Video {
                    width: self.primary,
                    height: self.secondary,
                    alpha: self.packets.iter().any(|packet| !packet.alpha.is_empty()),
                },
                default_duration_ns: None,
                codec_delay_ns: 0,
                seek_preroll_ns: 0,
            }],
            packets,
        })
    }
}
