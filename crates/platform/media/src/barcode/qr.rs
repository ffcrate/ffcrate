use super::{Binary, rs};
use alloc::{format, string::String, vec, vec::Vec};

// Number of Reed-Solomon symbols and blocks by QR version and correction level.
const PARITY: [[usize; 40]; 4] = [
    [
        7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30,
        30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
    [
        10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28,
        28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28,
    ],
    [
        13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30, 30,
        30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
    [
        17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24, 30,
        30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
];
const BLOCKS: [[usize; 40]; 4] = [
    [
        1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13,
        14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25,
    ],
    [
        1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23,
        25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49,
    ],
    [
        1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29,
        34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62, 65, 68,
    ],
    [
        1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32, 35,
        37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81,
    ],
];
const ALPHANUMERIC: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
}
impl Point {
    fn difference(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
        }
    }
    fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }
    fn cross(self, other: Self) -> f32 {
        self.x * other.y - self.y * other.x
    }
    fn square(self) -> f32 {
        self.dot(self)
    }
}

struct Finder {
    center: Point,
    module: f32,
    sightings: u32,
}

pub(super) fn locate(image: &Binary) -> Vec<String> {
    let mut candidates: Vec<Finder> = Vec::new();
    for y in (0..image.height).step_by((image.height / 340).max(1)) {
        let mut runs = [0; 5];
        let mut black = image.at(0, y);
        for x in 0..=image.width {
            let pixel = x < image.width && image.at(x, y);
            if pixel != black {
                if black && let Some(width) = module(runs) {
                    let middle = (x - runs[4] - runs[3]) as f32 - runs[2] as f32 / 2.0;
                    if let Some(vertical) = cross_check(image, middle as usize, y, width) {
                        let point = Point {
                            x: middle,
                            y: vertical,
                        };
                        if let Some(found) = candidates.iter_mut().find(|found| {
                            found.center.difference(point).square() < width * width * 2.25
                                && width > found.module * 0.6
                                && width < found.module * 1.7
                        }) {
                            let weight = 1.0 / (found.sightings + 1) as f32;
                            found.center.x += (point.x - found.center.x) * weight;
                            found.center.y += (point.y - found.center.y) * weight;
                            found.module += (width - found.module) * weight;
                            found.sightings += 1;
                        } else if candidates.len() < 96 {
                            candidates.push(Finder {
                                center: point,
                                module: width,
                                sightings: 1,
                            });
                        }
                    }
                }
                runs.rotate_left(1);
                runs[4] = 0;
                black = pixel;
            }
            runs[4] += 1;
        }
    }
    candidates.sort_by_key(|candidate| core::cmp::Reverse(candidate.sightings));
    candidates.truncate(18);
    let mut results = Vec::new();
    let mut attempts = 0;
    for (index, corner) in candidates.iter().enumerate() {
        for (i, first) in candidates.iter().enumerate() {
            if index == i {
                continue;
            }
            for other in candidates.iter().skip(i + 1) {
                let mut a = first.center.difference(corner.center);
                let mut b = other.center.difference(corner.center);
                let size_a = length(a.square());
                let size_b = length(b.square());
                let module = (first.module + other.module + corner.module) / 3.0;
                if size_a.min(size_b) < module * 12.0
                    || size_a.max(size_b) > module * 190.0
                    || size_a.max(size_b) > size_a.min(size_b) * 1.65
                    || a.dot(b).abs() > size_a * size_b * 0.35
                    || [first.module, other.module, corner.module]
                        .iter()
                        .any(|&width| width < module * 0.55 || width > module * 1.7)
                {
                    continue;
                }
                if a.cross(b) < 0.0 {
                    core::mem::swap(&mut a, &mut b);
                }
                let guess = (((size_a + size_b) / 2.0 / module - 14.0) / 4.0 + 1.5) as usize;
                for version in [guess, guess.saturating_sub(1), guess + 1] {
                    if !(1..=40).contains(&version) {
                        continue;
                    }
                    attempts += 1;
                    if attempts > 160 {
                        return results;
                    }
                    let size = version * 4 + 17;
                    let bitmap = sample(image, corner.center, a, b, size);
                    if let Some(value) = decode(&bitmap, version) {
                        if !results.contains(&value) {
                            results.push(value);
                        }
                        break;
                    }
                }
            }
        }
    }
    results
}

fn length(square: f32) -> f32 {
    if square <= 0.0 {
        return 0.0;
    }
    // Exponent midpoint gives a close starting value for the Newton iterations.
    let mut result = f32::from_bits((square.to_bits() >> 1) + 0x1fc0_0000);
    for _ in 0..4 {
        result = (result + square / result) * 0.5;
    }
    result
}

fn module(runs: [usize; 5]) -> Option<f32> {
    if runs.contains(&0) {
        return None;
    }
    let width = runs.iter().sum::<usize>() as f32 / 7.0;
    [1.0, 1.0, 3.0, 1.0, 1.0]
        .into_iter()
        .zip(runs)
        .all(|(multiple, run)| (run as f32 - multiple * width).abs() < multiple * width * 0.52)
        .then_some(width)
}

fn cross_check(image: &Binary, x: usize, y: usize, expected: f32) -> Option<f32> {
    if x >= image.width || !image.at(x, y) {
        return None;
    }
    let mut top = y as isize;
    let mut bottom = y;
    let mut runs = [0; 5];
    for (index, dark) in [(2, true), (1, false), (0, true)] {
        while top >= 0 && image.at(x, top as usize) == dark {
            runs[index] += 1;
            top -= 1;
        }
    }
    for (index, dark) in [(2, true), (3, false), (4, true)] {
        while bottom < image.height && image.at(x, bottom) == dark {
            runs[index] += 1;
            bottom += 1;
        }
    }
    runs[2] -= 1;
    let width = module(runs)?;
    (width > expected * 0.58 && width < expected * 1.7)
        .then_some((bottom - runs[4] - runs[3]) as f32 - runs[2] as f32 / 2.0)
}

fn sample(image: &Binary, top_left: Point, a: Point, b: Point, size: usize) -> Vec<bool> {
    let sample_point = |point: Point| {
        point.x >= 0.0
            && point.y >= 0.0
            && (point.x as usize) < image.width
            && (point.y as usize) < image.height
            && image.at(point.x as usize, point.y as usize)
    };
    let affine = |x: f32, y: f32| Point {
        x: top_left.x + a.x * x + b.x * y,
        y: top_left.y + a.y * x + b.y * y,
    };
    let steps = (size - 7) as f32;
    let mut correction = Point { x: 0.0, y: 0.0 };
    if size > 21 {
        let expected = 1.0 - 3.0 / steps;
        let center = affine(expected, expected);
        let unit = length(a.square()).min(length(b.square())) / steps;
        let search = (unit * 4.5).clamp(4.0, 22.0) as i32;
        let mut score = 4.0;
        for y in -search..=search {
            for x in -search..=search {
                let candidate = Point {
                    x: center.x + x as f32,
                    y: center.y + y as f32,
                };
                if !sample_point(candidate) {
                    continue;
                }
                let mut errors = 0;
                for dy in -2_i32..=2 {
                    for dx in -2_i32..=2 {
                        let found = sample_point(Point {
                            x: candidate.x + (a.x * dx as f32 + b.x * dy as f32) / steps,
                            y: candidate.y + (a.y * dx as f32 + b.y * dy as f32) / steps,
                        });
                        let expected = !matches!(dx.abs().max(dy.abs()), 1);
                        if found != expected {
                            errors += 1;
                        }
                    }
                }
                let candidate_score = errors as f32 + (x * x + y * y) as f32 * 0.0004;
                if candidate_score < score {
                    score = candidate_score;
                    correction = Point {
                        x: x as f32 / (expected * expected),
                        y: y as f32 / (expected * expected),
                    };
                }
            }
        }
    }
    let mut bitmap = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            let (x, y) = ((x as f32 - 3.0) / steps, (y as f32 - 3.0) / steps);
            let mut point = affine(x, y);
            point.x += correction.x * x * y;
            point.y += correction.y * x * y;
            bitmap.push(sample_point(point));
        }
    }
    bitmap
}

fn format_word(value: u16) -> u16 {
    let mut residue = value << 10;
    for shift in (0..5).rev() {
        if residue & (1 << (shift + 10)) != 0 {
            residue ^= 0x537 << shift;
        }
    }
    ((value << 10) | residue) ^ 0x5412
}

fn decode(bitmap: &[bool], version: usize) -> Option<String> {
    let size = version * 4 + 17;
    let bit = |x, y| bitmap[y * size + x];
    let first = (0..15).fold(0_u16, |out, i| {
        let (x, y) = match i {
            0..=5 => (8, i),
            6 => (8, 7),
            7 => (8, 8),
            8 => (7, 8),
            _ => (14 - i, 8),
        };
        out | (u16::from(bit(x, y)) << i)
    });
    let second = (0..15).fold(0_u16, |out, i| {
        let (x, y) = if i < 8 {
            (size - 1 - i, 8)
        } else {
            (8, size - 15 + i)
        };
        out | (u16::from(bit(x, y)) << i)
    });
    let (flips, format) = (0..32_u16)
        .map(|value| {
            let corrected = format_word(value);
            (
                (corrected ^ first)
                    .count_ones()
                    .min((corrected ^ second).count_ones()),
                value,
            )
        })
        .min()?;
    if flips > 3 {
        return None;
    }
    let level = match format >> 3 {
        1 => 0,
        0 => 1,
        3 => 2,
        _ => 3,
    };
    let mask = format & 7;
    let fixed = function_modules(size, version);
    let mut bytes = Vec::new();
    let mut word = 0_u8;
    let mut count = 0;
    let mut current = size - 1;
    let mut up = true;
    while current > 0 {
        if current == 6 {
            current -= 1;
        }
        for index in 0..size {
            let y = if up { size - 1 - index } else { index };
            for x in [current, current - 1] {
                if fixed[y * size + x] {
                    continue;
                }
                let whiten = match mask {
                    0 => (x + y) % 2,
                    1 => y % 2,
                    2 => x % 3,
                    3 => (x + y) % 3,
                    4 => (x / 3 + y / 2) % 2,
                    5 => x * y % 2 + x * y % 3,
                    6 => (x * y % 2 + x * y % 3) % 2,
                    _ => ((x + y) % 2 + x * y % 3) % 2,
                } == 0;
                word = (word << 1) | u8::from(bit(x, y) ^ whiten);
                count += 1;
                if count == 8 {
                    bytes.push(word);
                    word = 0;
                    count = 0;
                }
            }
        }
        up = !up;
        current = current.saturating_sub(2);
    }
    let payload = deinterleave(
        bytes,
        BLOCKS[level][version - 1],
        PARITY[level][version - 1],
    )?;
    parse_payload(&payload, version)
}

fn function_modules(size: usize, version: usize) -> Vec<bool> {
    let mut fixed = vec![false; size * size];
    let mut mark = |x: usize, y: usize, w: usize, h: usize| {
        for row in y..y + h {
            fixed[row * size + x..row * size + x + w].fill(true);
        }
    };
    mark(0, 0, 9, 9);
    mark(size - 8, 0, 8, 9);
    mark(0, size - 8, 9, 8);
    mark(6, 9, 1, size - 17);
    mark(9, 6, size - 17, 1);
    if version >= 7 {
        mark(size - 11, 0, 3, 6);
        mark(0, size - 11, 6, 3);
    }
    if version > 1 {
        let count = version / 7 + 2;
        let step = (version * 8 + count * 3 + 5) / ((count - 1) * 4) * 2;
        let pos = |index| {
            if index == 0 {
                6
            } else {
                size - 7 - (count - 1 - index) * step
            }
        };
        for row in 0..count {
            for col in 0..count {
                if (row == 0 && (col == 0 || col + 1 == count)) || (col == 0 && row + 1 == count) {
                    continue;
                }
                mark(pos(col) - 2, pos(row) - 2, 5, 5);
            }
        }
    }
    fixed
}

fn deinterleave(raw: Vec<u8>, count: usize, parity: usize) -> Option<Vec<u8>> {
    let short = raw.len().checked_div(count)?.checked_sub(parity)?;
    let small = count - raw.len() % count;
    let mut blocks: Vec<_> = (0..count)
        .map(|index| Vec::with_capacity(short + parity + usize::from(index >= small)))
        .collect();
    let mut input = raw.into_iter();
    for _ in 0..short {
        for block in &mut blocks {
            block.push(input.next()?);
        }
    }
    for block in &mut blocks[small..] {
        block.push(input.next()?);
    }
    for _ in 0..parity {
        for block in &mut blocks {
            block.push(input.next()?);
        }
    }
    if input.next().is_some() {
        return None;
    }
    let mut result = Vec::new();
    for mut block in blocks {
        rs::repair(&mut block, parity)?;
        result.extend_from_slice(&block[..block.len() - parity]);
    }
    Some(result)
}

struct Bits<'a> {
    bytes: &'a [u8],
    index: usize,
}
impl Bits<'_> {
    fn read(&mut self, count: usize) -> Option<usize> {
        (0..count).try_fold(0, |value, _| {
            let byte = *self.bytes.get(self.index / 8)?;
            let bit = usize::from((byte >> (7 - self.index % 8)) & 1);
            self.index += 1;
            Some((value << 1) | bit)
        })
    }
}

fn parse_payload(bytes: &[u8], version: usize) -> Option<String> {
    let mut bits = Bits { bytes, index: 0 };
    let size = usize::from(version >= 10) + usize::from(version >= 27);
    let mut text = String::new();
    let mut gs1 = false;
    let mut encoding = None;
    while let Some(mode) = bits.read(4) {
        match mode {
            0 => break,
            5 => {
                gs1 = true;
                continue;
            }
            9 => {
                bits.read(8)?;
                gs1 = true;
                continue;
            }
            7 => {
                let head = bits.read(8)?;
                encoding = Some(match head {
                    0..=127 => head,
                    128..=191 => ((head & 63) << 8) | bits.read(8)?,
                    192..=223 => ((head & 31) << 16) | bits.read(16)?,
                    _ => return None,
                });
                if !matches!(encoding, Some(3 | 26)) {
                    return None;
                }
                continue;
            }
            _ => {}
        }
        let widths = match mode {
            1 => [10, 12, 14],
            2 => [9, 11, 13],
            4 => [8, 16, 16],
            _ => return None,
        };
        let length = bits.read(widths[size])?;
        if length == 0 || length > 7089 {
            return None;
        }
        match mode {
            1 => {
                for _ in 0..length / 3 {
                    let value = bits.read(10)?;
                    if value >= 1000 {
                        return None;
                    }
                    text.push_str(&format!("{value:03}"));
                }
                if length % 3 != 0 {
                    let width = length % 3;
                    let value = bits.read(if width == 1 { 4 } else { 7 })?;
                    if value >= if width == 1 { 10 } else { 100 } {
                        return None;
                    }
                    text.push_str(&format!("{value:0width$}"));
                }
            }
            2 => {
                let mut characters = Vec::with_capacity(length);
                for _ in 0..length / 2 {
                    let code = bits.read(11)?;
                    characters.push(*ALPHANUMERIC.get(code / 45)?);
                    characters.push(*ALPHANUMERIC.get(code % 45)?);
                }
                if length % 2 != 0 {
                    characters.push(*ALPHANUMERIC.get(bits.read(6)?)?);
                }
                let mut chars = characters.into_iter().peekable();
                while let Some(character) = chars.next() {
                    if gs1 && character == b'%' {
                        if chars.peek() == Some(&b'%') {
                            chars.next();
                            text.push('%');
                        } else {
                            text.push('\u{1d}');
                        }
                    } else {
                        text.push(char::from(character));
                    }
                }
            }
            4 => {
                let raw = (0..length)
                    .map(|_| bits.read(8).map(|byte| byte as u8))
                    .collect::<Option<Vec<_>>>()?;
                if encoding != Some(3)
                    && let Ok(value) = core::str::from_utf8(&raw)
                {
                    text.push_str(value);
                } else if encoding != Some(26) {
                    text.extend(raw.into_iter().map(char::from));
                } else {
                    return None;
                }
            }
            _ => unreachable!(),
        }
    }
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(text: &str) -> (Vec<bool>, usize) {
        let rows = text.lines().collect::<Vec<_>>();
        (
            rows.iter()
                .flat_map(|row| row.bytes().map(|value| value == b'1'))
                .collect(),
            rows.len(),
        )
    }

    #[test]
    fn decodes_a_warpable_camera_symbol_with_a_damaged_codeword() {
        let (mut symbol, size) = fixture(include_str!("fixtures/qr-small.txt"));
        assert_eq!(decode(&symbol, 1).as_deref(), Some("FFCRATE 42"));
        let last = symbol.len() - 1;
        symbol[last] = !symbol[last];
        let scale = 5;
        let frame_size = (size + 8) * scale;
        let mut pixels = vec![237; frame_size * frame_size];
        for y in 0..size {
            for x in 0..size {
                if !symbol[y * size + x] {
                    continue;
                }
                let top = (x + 4) * scale;
                let left = (size - 1 - y + 4) * scale;
                for row in top..top + scale {
                    pixels[row * frame_size + left..row * frame_size + left + scale].fill(42);
                }
            }
        }
        let frame = super::super::Luma::new(frame_size, frame_size, frame_size, &pixels).unwrap();
        let codes = super::super::scan_luma(frame, &[super::super::BarcodeFormat::Qr]);
        assert_eq!(codes[0].value, "FFCRATE 42");
    }

    #[test]
    fn decodes_multiple_qr_blocks_and_version_regions() {
        let (mut symbol, size) = fixture(include_str!("fixtures/qr-large.txt"));
        let end = symbol.len();
        symbol[end - 1] = !symbol[end - 1];
        symbol[end - size * 7 - 1] = !symbol[end - size * 7 - 1];
        assert_eq!(
            decode(&symbol, (size - 17) / 4).as_deref(),
            Some(
                "https://example.test/lesson?id=1042&mode=offline&asset=report&language=english&title=Safety+briefing&group=practical&view=worksheet"
            )
        );
    }
}
