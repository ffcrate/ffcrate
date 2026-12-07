use super::{Barcode, BarcodeFormat, Binary, push_unique};
use alloc::{string::String, vec::Vec};

const LEFT: [u8; 10] = [13, 25, 19, 61, 35, 49, 47, 59, 55, 11];
const EVEN: [u8; 10] = [39, 51, 27, 33, 29, 57, 5, 17, 9, 23];
const PARITY: [u8; 10] = [0, 11, 13, 14, 19, 25, 28, 21, 22, 26];

pub(super) fn locate(image: &Binary, requested: impl Fn(BarcodeFormat) -> bool) -> Vec<Barcode> {
    let mut results = Vec::new();
    for vertical in [false, true] {
        let (along, across) = if vertical {
            (image.height, image.width)
        } else {
            (image.width, image.height)
        };
        for offset in (0..across).step_by((across / 36).max(1)) {
            let mut line = (0..along)
                .map(|pos| {
                    if vertical {
                        image.at(offset, pos)
                    } else {
                        image.at(pos, offset)
                    }
                })
                .collect::<Vec<_>>();
            for reverse in [false, true] {
                if reverse {
                    line.reverse();
                }
                for (start, width) in guards(&line) {
                    for count in [67, 95] {
                        if let Some(value) = sample(&line, start, width, count) {
                            let format = if count == 67 {
                                BarcodeFormat::Ean8
                            } else {
                                BarcodeFormat::Ean13
                            };
                            if requested(BarcodeFormat::UpcA)
                                && format == BarcodeFormat::Ean13
                                && value.starts_with('0')
                            {
                                push_unique(&mut results, BarcodeFormat::UpcA, value[1..].into());
                            }
                            if requested(format) {
                                push_unique(&mut results, format, value);
                            }
                        }
                    }
                }
            }
        }
    }
    results
}

fn guards(row: &[bool]) -> impl Iterator<Item = (usize, f32)> + '_ {
    row.iter().enumerate().filter_map(|(start, &black)| {
        if !black || start == 0 || row[start - 1] {
            return None;
        }
        let runs = run_lengths(&row[start..]);
        let [a, b, c] = runs;
        let width = (a + b + c) as f32 / 3.0;
        if (a.min(b).min(c) as f32) < width * 0.55
            || a.max(b).max(c) as f32 > width * 1.55
            || width < 0.9
            || (start as f32) < width * 3.0
        {
            return None;
        }
        let quiet = (width * 3.0) as usize;
        row[start - quiet..start]
            .iter()
            .all(|&value| !value)
            .then_some((start, width))
    })
}

fn run_lengths(row: &[bool]) -> [usize; 3] {
    let mut counts = [0; 3];
    let mut index = 0;
    let mut dark = true;
    for &value in row {
        if value != dark {
            index += 1;
            dark = value;
        }
        if index == 3 {
            break;
        }
        counts[index] += 1;
    }
    counts
}

fn sample(row: &[bool], start: usize, width: f32, modules: usize) -> Option<String> {
    // Fit the module width to a trailing guard near the predicted end. A one-pixel
    // error in the starting guard otherwise accumulates across the whole symbol.
    let estimated = start as f32 + width * (modules - 3) as f32;
    let spread = (width * 9.0 + 2.0) as usize;
    let predicted = estimated as usize;
    let minimum = predicted.saturating_sub(spread).max(start + 1);
    let maximum = (predicted + spread).min(row.len().saturating_sub(3));
    for end in minimum..=maximum {
        if !row[end] || row[end - 1] {
            continue;
        }
        let trailing = run_lengths(&row[end..]);
        let step = (end - start + trailing.iter().sum::<usize>()) as f32 / modules as f32;
        if trailing
            .iter()
            .any(|&count| (count as f32 - step).abs() > step * 0.6)
        {
            continue;
        }
        let bit = |offset: usize| {
            row.get(start + ((offset as f32 + 0.5) * step) as usize)
                .copied()
                .unwrap_or(false)
        };
        if let Some(text) = decode(bit, modules) {
            return Some(text);
        }
    }
    None
}

fn decode(bit: impl Fn(usize) -> bool, modules: usize) -> Option<String> {
    let count = if modules == 67 { 4 } else { 6 };
    let read = |offset, length| {
        (offset..offset + length).fold(0_u8, |bits, index| bits * 2 + u8::from(bit(index)))
    };
    let middle = 3 + count * 7;
    if read(0, 3) != 0b101 || read(middle, 5) != 0b01010 || read(modules - 3, 3) != 0b101 {
        return None;
    }
    let mut digits = [0_u8; 13];
    let base = usize::from(count == 6);
    let mut parity = 0;
    for index in 0..count {
        let left = read(3 + 7 * index, 7);
        parity <<= 1;
        let digit = if let Some(digit) = LEFT.iter().position(|&code| code == left) {
            digit
        } else if count == 6 {
            parity |= 1;
            EVEN.iter().position(|&code| code == left)?
        } else {
            return None;
        };
        digits[base + index] = digit as u8;
        let right = read(middle + 5 + 7 * index, 7) ^ 127;
        digits[base + count + index] = LEFT.iter().position(|&code| code == right)? as u8;
    }
    if base != 0 {
        digits[0] = PARITY.iter().position(|&mask| mask == parity)? as u8;
    }
    let digits = &digits[..base + count * 2];
    let sum = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(index, &digit)| usize::from(digit) * if index % 2 == 0 { 1 } else { 3 })
        .sum::<usize>();
    sum.is_multiple_of(10).then(|| {
        digits
            .iter()
            .map(|&digit| char::from(b'0' + digit))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_ean8_and_finds_a_mirrored_frame() {
        let text = [9, 6, 3, 8, 5, 0, 7, 4];
        let mut row = alloc::vec![0_u8; 12];
        row.extend([1, 0, 1]);
        for digit in &text[..4] {
            row.extend((0..7).rev().map(|bit| (LEFT[*digit] >> bit) & 1));
        }
        row.extend([0, 1, 0, 1, 0]);
        for digit in &text[4..] {
            row.extend((0..7).rev().map(|bit| 1 ^ ((LEFT[*digit] >> bit) & 1)));
        }
        row.extend([1, 0, 1]);
        row.extend([0; 12]);
        let pixels = row
            .into_iter()
            .rev()
            .flat_map(|pixel| [if pixel == 1 { 0 } else { 255 }; 3])
            .collect::<Vec<_>>();
        let width = pixels.len();
        let frame = pixels.repeat(32);
        let result = super::super::scan_luma(
            super::super::Luma::new(width, 32, width, &frame).unwrap(),
            &[BarcodeFormat::Ean8],
        );
        assert_eq!(
            result,
            [Barcode {
                format: BarcodeFormat::Ean8,
                value: "96385074".into()
            }]
        );
    }
}
