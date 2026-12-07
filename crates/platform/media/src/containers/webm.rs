//! WebM elements, block lacing, alpha side data, indexing and remuxing.
use super::FormatError as Error;
use alloc::{
    string::{String, ToString},
    vec,
    vec::Vec,
};

const SEGMENT: u32 = 0x18538067;
const INFO: u32 = 0x1549a966;
const TRACKS: u32 = 0x1654ae6b;
const CLUSTER: u32 = 0x1f43b675;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Video {
        width: u32,
        height: u32,
        alpha: bool,
    },
    Audio {
        rate: f64,
        channels: u8,
    },
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub number: u64,
    pub codec: String,
    pub private: Vec<u8>,
    pub kind: Kind,
    pub default_duration_ns: Option<u64>,
    pub codec_delay_ns: u64,
    pub seek_preroll_ns: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Packet {
    pub track: u64,
    pub tick: u64,
    pub duration: Option<u64>,
    pub keyframe: bool,
    pub bytes: Vec<u8>,
    pub additions: Vec<(u64, Vec<u8>)>,
    pub references: Vec<i64>,
    pub discard_padding_ns: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WebM {
    pub timecode_scale_ns: u64,
    pub tracks: Vec<Track>,
    pub packets: Vec<Packet>,
}

impl WebM {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        let mut out = Self {
            timecode_scale_ns: 1_000_000,
            tracks: Vec::new(),
            packets: Vec::new(),
        };
        let mut root = Elements(bytes);
        let header = root.next().ok_or(Error::Truncated)??;
        if header.id != 0x1a45dfa3 || value(header.bytes, 0x4282)? != Some(b"webm") {
            return Err(Error::Unsupported);
        }
        let segment = root
            .find_map(|entry| match entry {
                Ok(e) if e.id != SEGMENT => None,
                other => Some(other),
            })
            .ok_or(Error::Truncated)??;
        for element in Elements(segment.bytes) {
            let element = element?;
            if element.id == INFO {
                out.timecode_scale_ns = number(element.bytes, 0x2ad7b1)?.unwrap_or(1_000_000);
            }
            if element.id == TRACKS {
                for entry in Elements(element.bytes) {
                    let entry = entry?;
                    if entry.id == 0xae {
                        out.tracks.push(track(entry.bytes)?);
                    }
                }
            }
        }
        if out.timecode_scale_ns == 0 || out.tracks.is_empty() || out.tracks.len() > 64 {
            return Err(Error::Invalid);
        }
        for entry in Elements(segment.bytes) {
            let entry = entry?;
            if entry.id != CLUSTER {
                continue;
            }
            let stamp = number(entry.bytes, 0xe7)?.ok_or(Error::Invalid)?;
            for block in Elements(entry.bytes) {
                let block = block?;
                match block.id {
                    0xa3 => out.read_block(stamp, block.bytes, None)?,
                    0xa0 => out.read_block(
                        stamp,
                        value(block.bytes, 0xa1)?.ok_or(Error::Invalid)?,
                        Some(block.bytes),
                    )?,
                    _ => {}
                }
            }
        }
        out.validate()?;
        Ok(out)
    }

    fn read_block(&mut self, stamp: u64, bytes: &[u8], group: Option<&[u8]>) -> Result<(), Error> {
        let (track, width) = vint(bytes, false)?;
        let selected = self
            .tracks
            .iter()
            .find(|item| item.number == track)
            .ok_or(Error::Invalid)?;
        let flags = bytes.get(width..width + 3).ok_or(Error::Truncated)?;
        let relative = i16::from_be_bytes(flags[..2].try_into().unwrap());
        let mut tick = stamp
            .checked_add_signed(i64::from(relative))
            .ok_or(Error::Invalid)?;
        let frames = unlaced(&bytes[width + 3..], (flags[2] >> 1) & 3)?;
        let mut additions = Vec::new();
        let mut references = Vec::new();
        let mut duration = None;
        let mut discard_padding_ns = 0;
        if let Some(group) = group {
            for field in Elements(group) {
                let field = field?;
                match field.id {
                    0xfb => references.push(signed(field.bytes)?),
                    0x9b => duration = Some(unsigned(field.bytes)?),
                    0x75a2 => discard_padding_ns = signed(field.bytes)?,
                    0x75a1 => {
                        for more in Elements(field.bytes) {
                            let more = more?;
                            if more.id == 0xa6 {
                                additions.push((
                                    number(more.bytes, 0xee)?.unwrap_or(1),
                                    value(more.bytes, 0xa5)?.ok_or(Error::Invalid)?.to_vec(),
                                ));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if frames.len() > 1
            && (!additions.is_empty() || discard_padding_ns != 0 || !references.is_empty())
        {
            return Err(Error::Unsupported);
        }
        let frame_duration = duration
            .map(|total| total / frames.len() as u64)
            .or(selected
                .default_duration_ns
                .map(|ns| ns / self.timecode_scale_ns));
        let keyframe = if group.is_some() {
            references.is_empty()
        } else {
            flags[2] & 0x80 != 0
        };
        for frame in frames {
            let duration = frame_duration.or_else(|| {
                if selected.codec == "A_OPUS" {
                    super::opus_samples(frame).ok().map(|samples| {
                        u64::from(samples) * 1_000_000_000 / 48_000 / self.timecode_scale_ns
                    })
                } else {
                    None
                }
            });
            self.packets.push(Packet {
                track,
                tick,
                duration,
                keyframe,
                bytes: frame.to_vec(),
                additions: additions.clone(),
                references: references.clone(),
                discard_padding_ns,
            });
            tick = tick
                .checked_add(duration.unwrap_or(0))
                .ok_or(Error::Limit)?;
        }
        Ok(())
    }

    pub fn seek(&self, tick: u64) -> Option<usize> {
        let video = self
            .tracks
            .iter()
            .find(|track| matches!(track.kind, Kind::Video { .. }))
            .map(|track| track.number);
        let matches =
            |packet: &Packet| video.is_none_or(|track| packet.track == track && packet.keyframe);
        self.packets
            .iter()
            .enumerate()
            .filter(|(_, packet)| matches(packet) && packet.tick <= tick)
            .max_by_key(|(_, packet)| packet.tick)
            .map(|(index, _)| index)
            .or_else(|| self.packets.iter().position(matches))
    }

    /// Remux from the closest video keyframe at or before `start`, returning that effective start.
    pub fn trim(&self, start: u64, end: u64) -> Result<(u64, Self), Error> {
        self.validate()?;
        if start >= end {
            return Err(Error::Invalid);
        }
        if self
            .tracks
            .iter()
            .filter(|track| matches!(track.kind, Kind::Video { .. }))
            .count()
            > 1
        {
            return Err(Error::Unsupported);
        }
        let actual = self
            .packets
            .get(self.seek(start).ok_or(Error::Invalid)?)
            .ok_or(Error::Invalid)?
            .tick;
        if actual >= end {
            return Err(Error::Invalid);
        }
        let packets = self
            .packets
            .iter()
            .filter(|packet| (actual..end).contains(&packet.tick))
            .cloned()
            .map(|mut packet| {
                packet.tick -= actual;
                packet
            })
            .collect();
        Ok((
            actual,
            Self {
                timecode_scale_ns: self.timecode_scale_ns,
                tracks: self.tracks.clone(),
                packets,
            },
        ))
    }

    pub fn write(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let mut data = Vec::new();
        let mut info = Vec::new();
        uint(&mut info, 0x2ad7b1, self.timecode_scale_ns);
        element(&mut info, 0x4d80, b"FFCrate");
        element(&mut info, 0x5741, b"FFCrate");
        let duration = self
            .packets
            .iter()
            .map(|packet| packet.tick.saturating_add(packet.duration.unwrap_or(0)))
            .max()
            .unwrap_or_default();
        element(&mut info, 0x4489, &(duration as f64).to_be_bytes());
        element(&mut data, INFO, &info);
        let mut tracks = Vec::new();
        for track in &self.tracks {
            write_track(&mut tracks, track);
        }
        element(&mut data, TRACKS, &tracks);
        let mut cluster = Vec::new();
        let mut start = self.packets.first().map_or(0, |packet| packet.tick);
        let mut cues = Vec::new();
        let mut position = data.len() as u64;
        let video = self
            .tracks
            .iter()
            .any(|track| matches!(track.kind, Kind::Video { .. }));
        uint(&mut cluster, 0xe7, start);
        for packet in &self.packets {
            let relative = i128::from(packet.tick) - i128::from(start);
            let keyframe = packet.keyframe
                && self
                    .tracks
                    .iter()
                    .any(|t| t.number == packet.track && matches!(t.kind, Kind::Video { .. }));
            if !(0..=32767).contains(&relative) || (keyframe && packet.tick > start) {
                element(&mut data, CLUSTER, &cluster);
                start = packet.tick;
                position = data.len() as u64;
                cluster.clear();
                uint(&mut cluster, 0xe7, start);
            }
            if keyframe || (!video && packet.tick == start) {
                cue(&mut cues, packet.tick, packet.track, position);
            }
            write_block(&mut cluster, packet, (packet.tick - start) as i16)?;
        }
        if !self.packets.is_empty() {
            element(&mut data, CLUSTER, &cluster);
        }
        element(&mut data, 0x1c53bb6b, &cues);
        let mut header = Vec::new();
        for (id, value) in [
            (0x4286, 1),
            (0x42f7, 1),
            (0x42f2, 4),
            (0x42f3, 8),
            (0x4287, 4),
            (0x4285, 2),
        ] {
            uint(&mut header, id, value);
        }
        element(&mut header, 0x4282, b"webm");
        let mut file = Vec::new();
        element(&mut file, 0x1a45dfa3, &header);
        element(&mut file, SEGMENT, &data);
        Ok(file)
    }

    fn validate(&self) -> Result<(), Error> {
        if self.timecode_scale_ns == 0 || self.tracks.is_empty() || self.tracks.len() > 64 {
            return Err(Error::Invalid);
        }
        for (index, track) in self.tracks.iter().enumerate() {
            if track.number == 0
                || track.number >= (1 << 56) - 1
                || track.codec.is_empty()
                || track.private.len() > 1024 * 1024
                || self.tracks[..index]
                    .iter()
                    .any(|entry| entry.number == track.number)
            {
                return Err(Error::Invalid);
            }
        }
        if self.packets.iter().any(|packet| {
            packet.bytes.len() > 32 * 1024 * 1024
                || !self.tracks.iter().any(|track| track.number == packet.track)
        }) {
            return Err(Error::Limit);
        }
        Ok(())
    }
}

struct Element<'a> {
    id: u32,
    bytes: &'a [u8],
}
struct Elements<'a>(&'a [u8]);
impl<'a> Iterator for Elements<'a> {
    type Item = Result<Element<'a>, Error>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.0.is_empty() {
            return None;
        }
        let remaining = core::mem::take(&mut self.0);
        Some((|| {
            let (id, width) = vint(remaining, true)?;
            let id = u32::try_from(id).map_err(|_| Error::Invalid)?;
            let (size, size_width) = vint(&remaining[width..], false)?;
            let rest = &remaining[width + size_width..];
            let unknown = size == (1 << (size_width * 7)) - 1;
            if unknown && id != SEGMENT && id != CLUSTER {
                return Err(Error::Unsupported);
            }
            let data = if unknown && id == CLUSTER {
                unknown_cluster(rest)?
            } else if unknown {
                rest
            } else {
                rest.get(..usize::try_from(size).map_err(|_| Error::Limit)?)
                    .ok_or(Error::Truncated)?
            };
            self.0 = &rest[data.len()..];
            Ok(Element { id, bytes: data })
        })())
    }
}

fn unknown_cluster(mut pending: &[u8]) -> Result<&[u8], Error> {
    let source = pending;
    while !pending.is_empty() {
        let (id, tag) = vint(pending, true)?;
        // These are Segment children. A new one terminates an unknown-sized Cluster.
        if matches!(
            id,
            0x114d9b74
                | 0x1549a966
                | 0x1654ae6b
                | 0x1f43b675
                | 0x1c53bb6b
                | 0x1941a469
                | 0x1043a770
                | 0x1254c367
                | 0x18538067
                | 0x1a45dfa3
        ) {
            break;
        }
        let (length, descriptor) = vint(&pending[tag..], false)?;
        if length == (1 << (descriptor * 7)) - 1 {
            return Err(Error::Unsupported);
        }
        let start = tag + descriptor;
        let size = usize::try_from(length).map_err(|_| Error::Limit)?;
        let end = start.checked_add(size).ok_or(Error::Limit)?;
        pending = pending.get(end..).ok_or(Error::Truncated)?;
    }
    Ok(&source[..source.len() - pending.len()])
}

fn vint(bytes: &[u8], id: bool) -> Result<(u64, usize), Error> {
    let &first = bytes.first().ok_or(Error::Truncated)?;
    let length = first.leading_zeros() as usize + 1;
    if length > (if id { 4 } else { 8 }) {
        return Err(Error::Invalid);
    }
    let rest = bytes.get(1..length).ok_or(Error::Truncated)?;
    let prefix = if id {
        first
    } else {
        first & ((0xff_u16 >> length) as u8)
    };
    Ok((
        rest.iter()
            .fold(u64::from(prefix), |acc, &byte| (acc << 8) | u64::from(byte)),
        length,
    ))
}

fn unlaced(mut bytes: &[u8], layout: u8) -> Result<Vec<&[u8]>, Error> {
    if layout == 0 {
        return Ok(vec![bytes]);
    }
    let (&count, remaining) = bytes.split_first().ok_or(Error::Truncated)?;
    bytes = remaining;
    let count = usize::from(count) + 1;
    if count < 2 {
        return Err(Error::Invalid);
    }
    let mut sizes = Vec::with_capacity(count);
    match layout {
        1 => {
            for _ in 1..count {
                let mut size = 0_usize;
                loop {
                    let (&value, remaining) = bytes.split_first().ok_or(Error::Truncated)?;
                    bytes = remaining;
                    size = size.checked_add(usize::from(value)).ok_or(Error::Limit)?;
                    if value != 255 {
                        break;
                    }
                }
                sizes.push(size);
            }
        }
        2 => {
            if bytes.len() % count != 0 {
                return Err(Error::Invalid);
            }
            sizes.resize(count - 1, bytes.len() / count);
        }
        3 => {
            let (length, width) = vint(bytes, false)?;
            let mut length = i128::from(length);
            sizes.push(usize::try_from(length).map_err(|_| Error::Limit)?);
            bytes = &bytes[width..];
            for _ in 2..count {
                let (difference, width) = vint(bytes, false)?;
                length += i128::from(difference) - ((1 << (width * 7 - 1)) - 1);
                sizes.push(usize::try_from(length).map_err(|_| Error::Invalid)?);
                bytes = &bytes[width..];
            }
        }
        _ => return Err(Error::Invalid),
    }
    let mut frames = Vec::with_capacity(count);
    for size in sizes {
        let (frame, remaining) = bytes.split_at_checked(size).ok_or(Error::Truncated)?;
        frames.push(frame);
        bytes = remaining;
    }
    frames.push(bytes);
    Ok(frames)
}

fn value(bytes: &[u8], key: u32) -> Result<Option<&[u8]>, Error> {
    for entry in Elements(bytes) {
        let entry = entry?;
        if entry.id == key {
            return Ok(Some(entry.bytes));
        }
    }
    Ok(None)
}
fn unsigned(bytes: &[u8]) -> Result<u64, Error> {
    if bytes.len() > 8 {
        return Err(Error::Invalid);
    }
    Ok(bytes
        .iter()
        .fold(0, |acc, &byte| (acc << 8) | u64::from(byte)))
}
fn signed(bytes: &[u8]) -> Result<i64, Error> {
    if bytes.is_empty() || bytes.len() > 8 {
        return Err(Error::Invalid);
    }
    let mut word = [if bytes[0] & 0x80 != 0 { 0xff } else { 0 }; 8];
    word[8 - bytes.len()..].copy_from_slice(bytes);
    Ok(i64::from_be_bytes(word))
}
fn number(bytes: &[u8], key: u32) -> Result<Option<u64>, Error> {
    value(bytes, key)?.map(unsigned).transpose()
}

fn track(bytes: &[u8]) -> Result<Track, Error> {
    let read = |key| number(bytes, key);
    let kind = match read(0x83)? {
        Some(1) => {
            let video = value(bytes, 0xe0)?.ok_or(Error::Invalid)?;
            let measure = |key| -> Result<u32, Error> {
                u32::try_from(number(video, key)?.ok_or(Error::Invalid)?).map_err(|_| Error::Limit)
            };
            Kind::Video {
                width: measure(0xb0)?,
                height: measure(0xba)?,
                alpha: number(video, 0x53c0)? == Some(1),
            }
        }
        Some(2) => {
            let audio = value(bytes, 0xe1)?.ok_or(Error::Invalid)?;
            let rate = match value(audio, 0xb5)? {
                Some(bytes) if bytes.len() == 8 => f64::from_be_bytes(bytes.try_into().unwrap()),
                Some(bytes) if bytes.len() == 4 => {
                    f64::from(f32::from_be_bytes(bytes.try_into().unwrap()))
                }
                None => 8000.0,
                _ => return Err(Error::Invalid),
            };
            if !rate.is_finite() || !(1.0..=1_000_000.0).contains(&rate) {
                return Err(Error::Invalid);
            }
            let channels =
                u8::try_from(number(audio, 0x9f)?.unwrap_or(1)).map_err(|_| Error::Limit)?;
            Kind::Audio { rate, channels }
        }
        _ => Kind::Other,
    };
    Ok(Track {
        number: read(0xd7)?.ok_or(Error::Invalid)?,
        codec: core::str::from_utf8(value(bytes, 0x86)?.ok_or(Error::Invalid)?)
            .map_err(|_| Error::Invalid)?
            .to_string(),
        private: value(bytes, 0x63a2)?.unwrap_or_default().into(),
        kind,
        default_duration_ns: read(0x23e383)?,
        codec_delay_ns: read(0x56aa)?.unwrap_or_default(),
        seek_preroll_ns: read(0x56bb)?.unwrap_or_default(),
    })
}

fn size(out: &mut Vec<u8>, value: u64) {
    let width = (1..=8)
        .find(|width| value + 1 < 1u64 << (7 * width))
        .expect("in-memory EBML size");
    out.extend_from_slice(&(value | (1 << (7 * width))).to_be_bytes()[8 - width..]);
}
fn uint(out: &mut Vec<u8>, id: u32, value: u64) {
    let width = 8 - (value.leading_zeros() as usize / 8).min(7);
    element(out, id, &value.to_be_bytes()[8 - width..]);
}
fn element(out: &mut Vec<u8>, id: u32, data: &[u8]) {
    out.extend_from_slice(&id.to_be_bytes()[id.leading_zeros() as usize / 8..]);
    size(out, data.len() as u64);
    out.extend_from_slice(data);
}
fn write_track(out: &mut Vec<u8>, track: &Track) {
    let mut entry = Vec::new();
    uint(&mut entry, 0xd7, track.number);
    uint(&mut entry, 0x73c5, track.number);
    element(&mut entry, 0x86, track.codec.as_bytes());
    if !track.private.is_empty() {
        element(&mut entry, 0x63a2, &track.private);
    }
    if let Some(ns) = track.default_duration_ns {
        uint(&mut entry, 0x23e383, ns);
    }
    if track.codec_delay_ns > 0 {
        uint(&mut entry, 0x56aa, track.codec_delay_ns);
    }
    if track.seek_preroll_ns > 0 {
        uint(&mut entry, 0x56bb, track.seek_preroll_ns);
    }
    let mut settings = Vec::new();
    match track.kind {
        Kind::Video {
            width,
            height,
            alpha,
        } => {
            uint(&mut entry, 0x83, 1);
            uint(&mut settings, 0xb0, u64::from(width));
            uint(&mut settings, 0xba, u64::from(height));
            if alpha {
                uint(&mut settings, 0x53c0, 1);
            }
            element(&mut entry, 0xe0, &settings);
        }
        Kind::Audio { rate, channels } => {
            uint(&mut entry, 0x83, 2);
            element(&mut settings, 0xb5, &rate.to_be_bytes());
            uint(&mut settings, 0x9f, u64::from(channels));
            element(&mut entry, 0xe1, &settings);
        }
        Kind::Other => uint(&mut entry, 0x83, 17),
    }
    element(out, 0xae, &entry);
}
fn write_block(out: &mut Vec<u8>, packet: &Packet, relative: i16) -> Result<(), Error> {
    let mut block = Vec::new();
    size(&mut block, packet.track);
    block.extend(relative.to_be_bytes());
    let group = !packet.additions.is_empty()
        || !packet.references.is_empty()
        || packet.discard_padding_ns != 0
        || (packet.duration.is_some() && packet.keyframe);
    block.push(if !group && packet.keyframe { 0x80 } else { 0 });
    block.extend_from_slice(&packet.bytes);
    if !group {
        element(out, 0xa3, &block);
        return Ok(());
    }
    if packet.keyframe != packet.references.is_empty() {
        return Err(Error::Invalid);
    }
    let mut wrapper = Vec::new();
    element(&mut wrapper, 0xa1, &block);
    if let Some(duration) = packet.duration {
        uint(&mut wrapper, 0x9b, duration);
    }
    if packet.discard_padding_ns != 0 {
        element(
            &mut wrapper,
            0x75a2,
            &packet.discard_padding_ns.to_be_bytes(),
        );
    }
    for reference in &packet.references {
        element(&mut wrapper, 0xfb, &reference.to_be_bytes());
    }
    if !packet.additions.is_empty() {
        let mut additions = Vec::new();
        for (id, bytes) in &packet.additions {
            let mut more = Vec::new();
            uint(&mut more, 0xee, *id);
            element(&mut more, 0xa5, bytes);
            element(&mut additions, 0xa6, &more);
        }
        element(&mut wrapper, 0x75a1, &additions);
    }
    element(out, 0xa0, &wrapper);
    Ok(())
}
fn cue(out: &mut Vec<u8>, stamp: u64, track: u64, position: u64) {
    let mut point = Vec::new();
    let mut destination = Vec::new();
    uint(&mut point, 0xb3, stamp);
    uint(&mut destination, 0xf7, track);
    uint(&mut destination, 0xf1, position);
    element(&mut point, 0xb7, &destination);
    element(out, 0xbb, &point);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_alpha_blocks_and_remuxes_from_keyframe() {
        let mut file = WebM {
            timecode_scale_ns: 1_000_000,
            tracks: vec![Track {
                number: 1,
                codec: "V_VP9".into(),
                private: vec![],
                kind: Kind::Video {
                    width: 512,
                    height: 512,
                    alpha: true,
                },
                default_duration_ns: Some(33_000_000),
                codec_delay_ns: 0,
                seek_preroll_ns: 0,
            }],
            packets: Vec::new(),
        };
        for (tick, keyframe) in [(0, true), (33, false), (66, true), (99, false)] {
            file.packets.push(Packet {
                track: 1,
                tick,
                duration: Some(33),
                keyframe,
                bytes: vec![4, 5],
                additions: vec![(1, vec![7, 8])],
                references: if keyframe { vec![] } else { vec![-33] },
                discard_padding_ns: 0,
            });
        }
        assert_eq!(WebM::read(&file.write().unwrap()).unwrap(), file);
        let (start, trimmed) = file.trim(80, 110).unwrap();
        assert_eq!(start, 66);
        assert_eq!(
            WebM::read(&trimmed.write().unwrap()).unwrap().packets[1].tick,
            33
        );
    }
}

#[cfg(test)]
mod streamed_clusters {
    use super::*;
    #[test]
    fn unknown_cluster_ends_at_the_next_segment_child() {
        let mut bytes = vec![0x1f, 0x43, 0xb6, 0x75, 0xff];
        let first = bytes.len();
        uint(&mut bytes, 0xe7, 100);
        element(
            &mut bytes,
            0xa3,
            &[0x81, 0, 0, 0x80, 0x1f, 0x43, 0xb6, 0x75],
        );
        let boundary = bytes.len();
        bytes.extend([0x1f, 0x43, 0xb6, 0x75, 0xff]);
        uint(&mut bytes, 0xe7, 110);
        element(&mut bytes, 0x1c53bb6b, &[]);
        let items: Vec<_> = Elements(&bytes).collect::<Result<Vec<_>, _>>().unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].bytes, &bytes[first..boundary]);
        assert_eq!(number(items[1].bytes, 0xe7).unwrap(), Some(110));
        assert_eq!(items[2].id, 0x1c53bb6b);
    }
}
