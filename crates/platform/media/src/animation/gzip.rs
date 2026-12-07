use alloc::{vec, vec::Vec};

use super::Error;

pub(super) fn expand(input: &[u8], limit: usize) -> Result<Vec<u8>, Error> {
    if input.len() < 18 || input[..3] != [31, 139, 8] || input[3] & 0xe0 != 0 {
        return Err(Error::Format);
    }
    let footer = input.len() - 8;
    let flags = input[3];
    let mut at = 10;
    if flags & 4 != 0 {
        let header = input.get(at..at + 2).ok_or(Error::Format)?;
        at += 2 + u16::from_le_bytes(header.try_into().unwrap()) as usize;
    }
    for flag in [8, 16] {
        if flags & flag != 0 {
            at += input
                .get(at..footer)
                .ok_or(Error::Format)?
                .iter()
                .position(|byte| *byte == 0)
                .ok_or(Error::Format)?
                + 1;
        }
    }
    if flags & 2 != 0 {
        let expected = input.get(at..at + 2).ok_or(Error::Format)?;
        if crc32(&input[..at]) as u16 != u16::from_le_bytes(expected.try_into().unwrap()) {
            return Err(Error::Format);
        }
        at += 2;
    }
    let body = input.get(at..footer).ok_or(Error::Format)?;
    let checksum = u32::from_le_bytes(input[footer..footer + 4].try_into().unwrap());
    let length = u32::from_le_bytes(input[footer + 4..].try_into().unwrap()) as usize;
    if length > limit {
        return Err(Error::Limit);
    }
    let output = deflate(body, length, limit)?;
    if crc32(&output) != checksum {
        return Err(Error::Format);
    }
    Ok(output)
}

pub(super) fn deflate(body: &[u8], length: usize, limit: usize) -> Result<Vec<u8>, Error> {
    if length > limit {
        return Err(Error::Limit);
    }
    let mut output = Vec::with_capacity(length);
    let mut bits = Bits {
        bytes: body,
        offset: 0,
    };
    loop {
        let last = bits.take(1)? != 0;
        match bits.take(2)? {
            0 => {
                bits.offset = bits.offset.div_ceil(8) * 8;
                let count = bits.take(16)?;
                if bits.take(16)? != (!count & 0xffff) {
                    return Err(Error::Format);
                }
                if output.len() + count as usize > length {
                    return Err(Error::Limit);
                }
                let index = bits.offset / 8;
                output.extend_from_slice(
                    body.get(index..index + count as usize)
                        .ok_or(Error::Format)?,
                );
                bits.offset += count as usize * 8;
            }
            1 => {
                let mut codes = [8; 288];
                codes[144..256].fill(9);
                codes[256..280].fill(7);
                inflate(
                    &mut bits,
                    &mut output,
                    length,
                    &Table::new(&codes)?,
                    &Table::new(&[5; 32])?,
                )?;
            }
            2 => {
                let (literal, distance) = dynamic(&mut bits)?;
                inflate(&mut bits, &mut output, length, &literal, &distance)?;
            }
            _ => return Err(Error::Format),
        }
        if last {
            break;
        }
    }
    if bits.offset.div_ceil(8) != body.len() || output.len() != length {
        return Err(Error::Format);
    }
    Ok(output)
}

struct Bits<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl Bits<'_> {
    fn peek(&self, count: u8) -> u32 {
        let start = self.offset / 8;
        let mut value = 0;
        for (index, &byte) in self
            .bytes
            .get(start..)
            .unwrap_or_default()
            .iter()
            .take(3)
            .enumerate()
        {
            value |= u32::from(byte) << (index * 8);
        }
        (value >> (self.offset % 8)) & ((1 << count) - 1)
    }

    fn take(&mut self, count: u8) -> Result<u32, Error> {
        if self.offset + count as usize > self.bytes.len() * 8 {
            return Err(Error::Format);
        }
        let value = self.peek(count);
        self.offset += count as usize;
        Ok(value)
    }
}

struct Table {
    width: u8,
    entries: Vec<(u16, u8)>,
}

impl Table {
    fn new(lengths: &[u8]) -> Result<Self, Error> {
        let width = lengths.iter().copied().max().unwrap_or(0);
        if width > 15 {
            return Err(Error::Format);
        }
        let mut counts = [0u32; 16];
        for &length in lengths {
            if length != 0 {
                counts[length as usize] += 1;
            }
        }
        let mut next = [0u32; 16];
        for length in 1..=width as usize {
            next[length] = (next[length - 1] + counts[length - 1]) << 1;
            if next[length] + counts[length] > (1 << length) {
                return Err(Error::Format);
            }
        }
        let mut entries = vec![(0, 0); 1 << width];
        for (symbol, &length) in lengths.iter().enumerate() {
            if length == 0 {
                continue;
            }
            let code = next[length as usize];
            next[length as usize] += 1;
            let reverse = (code.reverse_bits() >> (32 - length)) as usize;
            for entry in entries.iter_mut().skip(reverse).step_by(1 << length) {
                *entry = (symbol as u16, length);
            }
        }
        Ok(Self { width, entries })
    }

    fn read(&self, bits: &mut Bits<'_>) -> Result<u16, Error> {
        let (symbol, length) = self.entries[bits.peek(self.width) as usize];
        if length == 0 {
            return Err(Error::Format);
        }
        bits.take(length)?;
        Ok(symbol)
    }
}

fn dynamic(bits: &mut Bits<'_>) -> Result<(Table, Table), Error> {
    let literal = bits.take(5)? as usize + 257;
    let distance = bits.take(5)? as usize + 1;
    let length = bits.take(4)? as usize + 4;
    if literal > 286 {
        return Err(Error::Format);
    }
    let order = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    let mut lengths = [0; 19];
    for &index in &order[..length] {
        lengths[index] = bits.take(3)? as u8;
    }
    let reader = Table::new(&lengths)?;
    let mut expanded = Vec::with_capacity(literal + distance);
    while expanded.len() < literal + distance {
        let (value, repeats) = match reader.read(bits)? {
            value @ 0..=15 => (value as u8, 1),
            16 => (
                *expanded.last().ok_or(Error::Format)?,
                3 + bits.take(2)? as usize,
            ),
            17 => (0, 3 + bits.take(3)? as usize),
            18 => (0, 11 + bits.take(7)? as usize),
            _ => return Err(Error::Format),
        };
        let end = expanded.len() + repeats;
        if end > literal + distance {
            return Err(Error::Format);
        }
        expanded.resize(end, value);
    }
    if expanded[256] == 0 {
        return Err(Error::Format);
    }
    Ok((
        Table::new(&expanded[..literal])?,
        Table::new(&expanded[literal..])?,
    ))
}

fn inflate(
    bits: &mut Bits<'_>,
    output: &mut Vec<u8>,
    limit: usize,
    literal: &Table,
    distance: &Table,
) -> Result<(), Error> {
    const LENGTH: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const DISTANCE: [u16; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    loop {
        match literal.read(bits)? {
            byte @ 0..=255 => {
                if output.len() == limit {
                    return Err(Error::Limit);
                }
                output.push(byte as u8);
            }
            256 => return Ok(()),
            symbol @ 257..=285 => {
                let index = (symbol - 257) as usize;
                let extra = if (8..28).contains(&index) {
                    ((index - 4) / 4) as u8
                } else {
                    0
                };
                let count = usize::from(LENGTH[index]) + bits.take(extra)? as usize;
                let index = distance.read(bits)? as usize;
                let base = *DISTANCE.get(index).ok_or(Error::Format)?;
                let extra = (index / 2).saturating_sub(1) as u8;
                let back = usize::from(base) + bits.take(extra)? as usize;
                if back > output.len() {
                    return Err(Error::Format);
                }
                if output.len() + count > limit {
                    return Err(Error::Limit);
                }
                for _ in 0..count {
                    output.push(output[output.len() - back]);
                }
            }
            _ => return Err(Error::Format),
        }
    }
}

pub(super) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}
