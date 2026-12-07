use super::{Barcode, BarcodeFormat};
use alloc::{string::String, vec::Vec};

mod qr;
mod retail;
mod rs;

/// A bounded grayscale frame, with one byte per pixel and explicit row stride.
pub struct Luma<'a> {
    width: usize,
    height: usize,
    stride: usize,
    pixels: &'a [u8],
}

impl<'a> Luma<'a> {
    pub fn new(width: usize, height: usize, stride: usize, pixels: &'a [u8]) -> Option<Self> {
        (width >= 24
            && height >= 24
            && width <= 4096
            && height <= 4096
            && stride >= width
            && stride.checked_mul(height)? <= pixels.len()
            && width * height <= 4_194_304)
            .then_some(Self {
                width,
                height,
                stride,
                pixels,
            })
    }
}

pub fn scan_luma(frame: Luma<'_>, formats: &[BarcodeFormat]) -> Vec<Barcode> {
    let pixels = (0..frame.height)
        .flat_map(|row| &frame.pixels[row * frame.stride..row * frame.stride + frame.width]);
    let mut bins = [0_u32; 256];
    for &pixel in pixels.clone() {
        bins[usize::from(pixel)] += 1;
    }
    let Some(cutoff) = threshold(&bins) else {
        return Vec::new();
    };
    let image = Binary {
        width: frame.width,
        height: frame.height,
        black: pixels.map(|&value| value <= cutoff).collect(),
    };
    let requested = |format| formats.is_empty() || formats.contains(&format);
    let mut results = Vec::new();
    if requested(BarcodeFormat::Qr) {
        results.extend(qr::locate(&image).into_iter().map(|value| Barcode {
            format: BarcodeFormat::Qr,
            value,
        }));
    }
    if [
        BarcodeFormat::Ean8,
        BarcodeFormat::Ean13,
        BarcodeFormat::UpcA,
    ]
    .into_iter()
    .any(requested)
    {
        results.extend(retail::locate(&image, requested));
    }
    results
}

fn threshold(bins: &[u32; 256]) -> Option<u8> {
    let first = bins.iter().position(|&count| count != 0)?;
    let last = bins.iter().rposition(|&count| count != 0)?;
    if last - first < 24 {
        return None;
    }
    let total = bins.iter().sum::<u32>();
    let sum = bins
        .iter()
        .enumerate()
        .map(|(index, count)| index as u64 * u64::from(*count))
        .sum::<u64>();
    let (mut count, mut weight, mut best, mut cutoff) = (0, 0, 0.0, first);
    for (index, &samples) in bins.iter().enumerate().take(last) {
        count += samples;
        weight += index as u64 * u64::from(samples);
        if count == 0 {
            continue;
        }
        let delta =
            weight as f64 / f64::from(count) - (sum - weight) as f64 / f64::from(total - count);
        let score = f64::from(count) * f64::from(total - count) * delta * delta;
        if score > best {
            best = score;
            cutoff = index;
        }
    }
    Some(cutoff as u8)
}

struct Binary {
    width: usize,
    height: usize,
    black: Vec<bool>,
}

impl Binary {
    fn at(&self, x: usize, y: usize) -> bool {
        self.black[y * self.width + x]
    }
}

fn push_unique(out: &mut Vec<Barcode>, format: BarcodeFormat, value: String) {
    if out.len() < 16
        && !out
            .iter()
            .any(|entry| entry.format == format && entry.value == value)
    {
        out.push(Barcode { format, value });
    }
}
