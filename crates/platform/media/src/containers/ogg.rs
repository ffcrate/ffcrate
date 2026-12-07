//! Ogg Opus framing, packet boundaries, granule positions and packet-aligned editing.
use alloc::{vec, vec::Vec};

use super::FormatError;
const POLYNOMIAL: u32 = 0x04c11db7;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OpusPacket {
    pub bytes: Vec<u8>,
    /// Number of 48 kHz samples represented by this packet.
    pub samples: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OggOpus {
    pub head: Vec<u8>,
    pub tags: Vec<u8>,
    pub packets: Vec<OpusPacket>,
    pub end_granule: u64,
}

impl OggOpus {
    pub fn new(channels: u8, pre_skip: u16, packets: Vec<Vec<u8>>) -> Result<Self, FormatError> {
        if !(1..=2).contains(&channels) {
            return Err(FormatError::Unsupported);
        }
        let mut head = b"OpusHead\x01".to_vec();
        head.push(channels);
        head.extend(pre_skip.to_le_bytes());
        head.extend(48_000_u32.to_le_bytes());
        head.extend([0, 0, 0]);
        let packets = packets
            .into_iter()
            .map(packet)
            .collect::<Result<Vec<_>, _>>()?;
        let end_granule = packets.iter().map(|packet| u64::from(packet.samples)).sum();
        let tags = b"OpusTags\x07\0\0\0FFCrate\0\0\0\0".to_vec();
        let output = Self {
            head,
            tags,
            packets,
            end_granule,
        };
        output.validate()?;
        Ok(output)
    }

    pub fn channels(&self) -> u8 {
        self.head.get(9).copied().unwrap_or_default()
    }
    pub fn pre_skip(&self) -> u16 {
        self.head
            .get(10..12)
            .and_then(|bytes| bytes.try_into().ok())
            .map(u16::from_le_bytes)
            .unwrap_or_default()
    }
    pub fn duration_samples(&self) -> u64 {
        self.end_granule.saturating_sub(u64::from(self.pre_skip()))
    }

    pub fn read(mut input: &[u8]) -> Result<Self, FormatError> {
        let mut serial = None;
        let mut seq = 0_u32;
        let mut pending = Vec::new();
        let mut packets = Vec::new();
        let mut end = None;
        while !input.is_empty() {
            let header = input.get(..27).ok_or(FormatError::Truncated)?;
            if &header[..5] != b"OggS\0" || header[5] & !7 != 0 {
                return Err(FormatError::Invalid);
            }
            let count = usize::from(header[26]);
            let laces = input.get(27..27 + count).ok_or(FormatError::Truncated)?;
            let length = usize::from(27_u16)
                + count
                + laces.iter().map(|&len| usize::from(len)).sum::<usize>();
            let page = input.get(..length).ok_or(FormatError::Truncated)?;
            if crc(page) != u32::from_le_bytes(header[22..26].try_into().unwrap()) {
                return Err(FormatError::Checksum);
            }
            let stream = u32::from_le_bytes(header[14..18].try_into().unwrap());
            let first = serial.is_none();
            if *serial.get_or_insert(stream) != stream {
                return Err(FormatError::Unsupported);
            }
            if u32::from_le_bytes(header[18..22].try_into().unwrap()) != seq
                || (!pending.is_empty() != (header[5] & 1 != 0))
                || (first != (header[5] & 2 != 0))
                || end.is_some()
            {
                return Err(FormatError::Invalid);
            }
            seq = seq.wrapping_add(1);
            let mut cursor = 27 + count;
            for &lace in laces {
                let size = usize::from(lace);
                pending.extend_from_slice(&page[cursor..cursor + size]);
                cursor += size;
                if pending.len() > 1024 * 1024 {
                    return Err(FormatError::Limit);
                }
                if lace < 255 {
                    packets.push(core::mem::take(&mut pending));
                }
            }
            if header[5] & 4 != 0 {
                end = Some(u64::from_le_bytes(header[6..14].try_into().unwrap()));
            }
            input = &input[length..];
        }
        if !pending.is_empty() {
            return Err(FormatError::Truncated);
        }
        let mut packets = packets.into_iter();
        let head = packets.next().ok_or(FormatError::Invalid)?;
        let tags = packets.next().ok_or(FormatError::Invalid)?;
        let output = Self {
            head,
            tags,
            packets: packets.map(packet).collect::<Result<_, _>>()?,
            end_granule: end.ok_or(FormatError::Truncated)?,
        };
        output.validate()?;
        Ok(output)
    }

    pub fn write(&self, serial: u32) -> Result<Vec<u8>, FormatError> {
        self.validate()?;
        let mut output = Vec::new();
        let mut sequence = 0_u32;
        write_packet(&mut output, &self.head, serial, &mut sequence, 0, 2);
        write_packet(&mut output, &self.tags, serial, &mut sequence, 0, 0);
        let mut granule = 0_u64;
        for (index, packet) in self.packets.iter().enumerate() {
            granule = granule
                .checked_add(u64::from(packet.samples))
                .ok_or(FormatError::Limit)?;
            let last = index + 1 == self.packets.len();
            write_packet(
                &mut output,
                &packet.bytes,
                serial,
                &mut sequence,
                if last { self.end_granule } else { granule },
                u8::from(last) * 4,
            );
        }
        Ok(output)
    }

    /// Keep a sample range. Decode preroll remains in the output and is skipped by OpusHead.
    pub fn trim(&self, start: u64, end: u64) -> Result<Self, FormatError> {
        self.validate()?;
        if start >= end || end > self.duration_samples() {
            return Err(FormatError::Invalid);
        }
        let start = start + u64::from(self.pre_skip());
        let end = end + u64::from(self.pre_skip());
        let mut offset = 0;
        let mut decode_start = None;
        let mut packets = Vec::new();
        for packet in &self.packets {
            let next = offset + u64::from(packet.samples);
            if next > start.saturating_sub(3840) && offset < end {
                decode_start.get_or_insert(offset);
                packets.push(packet.clone());
            }
            offset = next;
            if offset >= end {
                break;
            }
        }
        let decode_start = decode_start.ok_or(FormatError::Invalid)?;
        let pre_skip = u16::try_from(start - decode_start).map_err(|_| FormatError::Limit)?;
        let mut head = self.head.clone();
        head[10..12].copy_from_slice(&pre_skip.to_le_bytes());
        Ok(Self {
            head,
            tags: self.tags.clone(),
            packets,
            end_granule: end - decode_start,
        })
    }

    fn validate(&self) -> Result<(), FormatError> {
        if self.head.len() < 19
            || !self.head.starts_with(b"OpusHead")
            || self.head[8] & 0xf0 != 0
            || self.channels() == 0
            || !self.tags.starts_with(b"OpusTags")
            || self.tags.len() < 16
            || self.tags.len() > 1024 * 1024
            || self.packets.is_empty()
        {
            return Err(FormatError::Invalid);
        }
        if self.head[18] == 0 && self.channels() > 2
            || self.head[18] != 0 && self.head.len() < 21 + usize::from(self.channels())
        {
            return Err(FormatError::Invalid);
        }
        let mut total = 0_u64;
        for packet in &self.packets {
            if opus_samples(&packet.bytes)? != packet.samples {
                return Err(FormatError::Invalid);
            }
            total = total
                .checked_add(u64::from(packet.samples))
                .ok_or(FormatError::Limit)?;
        }
        if self.end_granule > total
            || self.end_granule < u64::from(self.pre_skip())
            || self.end_granule <= total - u64::from(self.packets.last().unwrap().samples)
        {
            return Err(FormatError::Invalid);
        }
        Ok(())
    }
}

pub fn opus_samples(bytes: &[u8]) -> Result<u32, FormatError> {
    if bytes.len() > 16 * 1024 {
        return Err(FormatError::Limit);
    }
    let &toc = bytes.first().ok_or(FormatError::Invalid)?;
    let config = (toc >> 3) as usize;
    let duration = if config < 12 {
        [480, 960, 1920, 2880][config % 4]
    } else if config < 16 {
        [480, 960][config % 2]
    } else {
        [120, 240, 480, 960][config % 4]
    };
    let frames = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => u32::from(*bytes.get(1).ok_or(FormatError::Truncated)? & 63),
    };
    let total = frames * duration;
    if total == 0 || total > 5760 {
        return Err(FormatError::Invalid);
    }
    Ok(total)
}

fn packet(bytes: Vec<u8>) -> Result<OpusPacket, FormatError> {
    Ok(OpusPacket {
        samples: opus_samples(&bytes)?,
        bytes,
    })
}

fn crc(page: &[u8]) -> u32 {
    let mut is = 0_u32;
    for (index, &byte) in page.iter().enumerate() {
        if !(22..26).contains(&index) {
            is ^= u32::from(byte) << 24;
        }
        for _ in 0..8 {
            is = if is >> 31 == 0 {
                is << 1
            } else {
                (is << 1) ^ POLYNOMIAL
            };
        }
    }
    is
}

fn write_packet(
    out: &mut Vec<u8>,
    data: &[u8],
    serial: u32,
    sequence: &mut u32,
    granule: u64,
    flags: u8,
) {
    let mut payload = data;
    let mut continued = false;
    loop {
        let complete = payload.len() < 65_025;
        let bytes = payload.len().min(65_025);
        let start = out.len();
        out.extend_from_slice(b"OggS\0");
        out.push((if continued { 1 } else { flags & 2 }) | if complete { flags & 4 } else { 0 });
        out.extend(if complete { granule } else { u64::MAX }.to_le_bytes());
        out.extend(serial.to_le_bytes());
        out.extend(sequence.to_le_bytes());
        out.extend([0; 4]);
        let count = bytes / 255 + usize::from(complete);
        out.push(count as u8);
        out.extend(vec![255; bytes / 255]);
        if complete {
            out.push((bytes % 255) as u8);
        }
        out.extend_from_slice(&payload[..bytes]);
        let checksum = crc(&out[start..]);
        out[start + 22..start + 26].copy_from_slice(&checksum.to_le_bytes());
        *sequence = sequence.wrapping_add(1);
        if complete {
            break;
        }
        payload = &payload[bytes..];
        continued = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_and_trim_correct_granule() {
        let packets = vec![vec![0xf8, 0xff, 0xfe]; 20];
        let file = OggOpus::new(1, 312, packets).unwrap();
        assert_eq!(OggOpus::read(&file.write(1).unwrap()).unwrap(), file);
        let crop = file.trim(6_001, 12_804).unwrap();
        let bytes = crop.write(12).unwrap();
        assert_eq!(OggOpus::read(&bytes).unwrap().duration_samples(), 6_803);
        let mut broken = bytes;
        broken[28] ^= 1;
        assert_eq!(OggOpus::read(&broken), Err(FormatError::Checksum));
    }
}
