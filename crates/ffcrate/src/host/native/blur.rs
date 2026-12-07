use std::{cell::RefCell, collections::VecDeque};

use crate::{Color, Rect};

// Backdrops are deliberately low frequency. Bound the convolution even on HiDPI windows.
const MAX_SAMPLES: usize = 36_000;
const RETAINED_FILTERS: usize = 3;

type Sample = [u8; 3];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Filter {
    width: usize,
    height: usize,
    radius: usize,
}

struct FilteredBackdrop {
    filter: Filter,
    input: Vec<Sample>,
    output: Vec<Sample>,
}

#[derive(Default)]
struct Buffers {
    sampled: Vec<Sample>,
    work: Vec<Sample>,
    row: Vec<[u8; 4]>,
    retained: VecDeque<FilteredBackdrop>,
}

thread_local! {
    static BUFFERS: RefCell<Buffers> = RefCell::new(Buffers::default());
}

impl Buffers {
    fn filter(&mut self, filter: Filter) {
        if let Some(index) = self
            .retained
            .iter()
            .position(|entry| entry.filter == filter && entry.input == self.sampled)
        {
            // Leave the most recently used result at the front for resampling.
            if index != 0
                && let Some(entry) = self.retained.remove(index)
            {
                self.retained.push_front(entry);
            }
            return;
        }

        let mut entry = if self.retained.len() == RETAINED_FILTERS {
            self.retained.pop_back().expect("full backdrop cache")
        } else {
            FilteredBackdrop {
                filter,
                input: Vec::new(),
                output: Vec::new(),
            }
        };
        entry.filter = filter;
        std::mem::swap(&mut entry.input, &mut self.sampled);
        entry.output.clear();
        entry.output.extend_from_slice(&entry.input);
        self.work.resize(entry.output.len(), [0; 3]);
        let (w, h, radius) = (filter.width, filter.height, filter.radius);
        for _ in 0..3 {
            pass(&entry.output, &mut self.work, h, w, w, 1, radius);
            pass(&self.work, &mut entry.output, w, h, 1, w, radius);
        }
        self.retained.push_front(entry);
    }
}

pub(super) struct Backdrop {
    pub area: Rect,
    pub clip: Rect,
    pub radius: f32,
    pub corners: f32,
    pub tint: Color,
    pub fade: bool,
}

/// Blur the pixels already drawn into a BGRA raster, including pixels just outside the panel.
/// Three small separable box passes approximate a Gaussian without a radius-dependent inner loop.
pub(super) fn apply(pixels: &mut [u8], stride: usize, height: usize, effect: Backdrop) {
    BUFFERS.with(|buffers| apply_with(&mut buffers.borrow_mut(), pixels, stride, height, effect));
}

fn apply_with(
    buffers: &mut Buffers,
    pixels: &mut [u8],
    stride: usize,
    height: usize,
    effect: Backdrop,
) {
    let width = stride / 4;
    let pixel_radius = ((effect.radius * 0.45).ceil() as usize).clamp(1, 48);
    let visible = effect.area.intersection(effect.clip);
    let left = (visible.x.floor() as usize).min(width);
    let top = (visible.y.floor() as usize).min(height);
    let right = ((visible.x + visible.width).ceil() as usize).min(width);
    let bottom = ((visible.y + visible.height).ceil() as usize).min(height);
    if !visible.visible() || left >= right || top >= bottom {
        return;
    }
    let pad = pixel_radius * 3;
    let x0 = left.saturating_sub(pad);
    let y0 = top.saturating_sub(pad);
    let x1 = (right + pad).min(width);
    let y1 = (bottom + pad).min(height);
    let (pixel_width, pixel_height) = (x1 - x0, y1 - y0);
    let mut step = 1;
    while pixel_width.div_ceil(step) * pixel_height.div_ceil(step) > MAX_SAMPLES {
        step += 1;
    }
    let (w, h) = (pixel_width.div_ceil(step), pixel_height.div_ceil(step));
    let radius = ((pixel_radius + step / 2) / step).max(1);
    buffers.sampled.clear();
    buffers.sampled.reserve(w * h);
    for y in (y0..y1).step_by(step) {
        let first = (y + step / 4).min(y1 - 1) * stride;
        let second = (y + step * 3 / 4).min(y1 - 1) * stride;
        for x in (x0..x1).step_by(step) {
            let l = (x + step / 4).min(x1 - 1) * 4;
            let r = (x + step * 3 / 4).min(x1 - 1) * 4;
            // Sampling both sides of a cell reduces aliasing from text and fine lines.
            buffers.sampled.push(core::array::from_fn(|channel| {
                ((u16::from(pixels[first + l + channel])
                    + u16::from(pixels[first + r + channel])
                    + u16::from(pixels[second + l + channel])
                    + u16::from(pixels[second + r + channel]))
                    / 4) as u8
            }));
        }
    }
    buffers.filter(Filter {
        width: w,
        height: h,
        radius,
    });
    let source = &buffers.retained[0].output;
    let corners = effect
        .corners
        .max(0.0)
        .min(effect.area.width.min(effect.area.height) / 2.0);
    let tint = [effect.tint.b, effect.tint.g, effect.tint.r];
    let opacity = u32::from(effect.tint.a);
    let row = &mut buffers.row;
    row.resize(right - left, [0; 4]);
    let mut previous_y = usize::MAX;
    for y in top..bottom {
        let sample_y = (y - y0) / step;
        if sample_y != previous_y {
            previous_y = sample_y;
            let samples = &source[sample_y * w..][..w];
            let first_sample = (left - x0) / step;
            let last_sample = (right - 1 - x0) / step;
            for (sample_x, &value) in samples
                .iter()
                .enumerate()
                .take(last_sample + 1)
                .skip(first_sample)
            {
                let start = (x0 + sample_x * step).max(left) - left;
                let end = (x0 + (sample_x + 1) * step).min(right) - left;
                let [b, g, r] = if opacity == 0 {
                    value
                } else {
                    core::array::from_fn(|channel| {
                        ((u32::from(value[channel]) * (255 - opacity)
                            + u32::from(tint[channel]) * opacity
                            + 127)
                            / 255) as u8
                    })
                };
                let pixel = [b, g, r, 255];
                row[start..end].fill(pixel);
            }
        }
        let dy = (corners
            - (y as f32 + 0.5 - effect.area.y)
                .min(effect.area.y + effect.area.height - y as f32 - 0.5))
        .max(0.0);
        if corners > 0.0 && dy > corners {
            continue;
        }
        let (start, end) = if corners > 0.0 && dy > 0.0 {
            let inset = corners - (corners * corners - dy * dy).max(0.0).sqrt();
            let start = ((effect.area.x + inset - 0.5).ceil() as usize).max(left);
            let end =
                ((effect.area.x + effect.area.width - inset + 0.5).floor() as usize).min(right);
            (start, end)
        } else {
            (left, right)
        };
        if start < end {
            let base = y * stride;
            let pixels = &mut pixels[base + start * 4..base + end * 4];
            let samples = &row[start - left..end - left];
            if effect.fade {
                let t =
                    (1.0 - (y as f32 + 0.5 - effect.area.y) / effect.area.height).clamp(0.0, 1.0);
                let weight = (t * t * (3.0 - 2.0 * t) * 256.0).round() as u16;
                if weight != 0 {
                    let keep = 256 - weight;
                    for (pixel, sample) in pixels.chunks_exact_mut(4).zip(samples) {
                        for channel in 0..3 {
                            let mixed = (u16::from(pixel[channel]) * keep
                                + u16::from(sample[channel]) * weight
                                + 128)
                                >> 8;
                            pixel[channel] = mixed as u8;
                        }
                    }
                }
            } else {
                pixels.copy_from_slice(samples.as_flattened());
            }
        }
    }
}

fn pass(
    source: &[[u8; 3]],
    dest: &mut [[u8; 3]],
    count: usize,
    length: usize,
    between: usize,
    step: usize,
    radius: usize,
) {
    let divisor = (radius * 2 + 1) as u32;
    // For 8-bit samples and at most 97 taps, this rounded-up fixed-point
    // reciprocal yields the same floor as division for every possible sum.
    let multiplier = (1u32 << 24).div_ceil(divisor);
    for line in 0..count {
        let base = line * between;
        let at = |offset: usize| source[base + offset.min(length - 1) * step];
        let [b, g, r] = at(0);
        let repeated = (radius + 1) as u32;
        let (mut blue, mut green, mut red) = (
            u32::from(b) * repeated,
            u32::from(g) * repeated,
            u32::from(r) * repeated,
        );
        for offset in 1..=radius {
            let [b, g, r] = at(offset);
            blue += u32::from(b);
            green += u32::from(g);
            red += u32::from(r);
        }
        for offset in 0..length {
            dest[base + offset * step] =
                [blue, green, red].map(|sum| ((sum * multiplier) >> 24) as u8);
            let [enter_b, enter_g, enter_r] = at(offset + radius + 1);
            let [leave_b, leave_g, leave_r] = at(offset.saturating_sub(radius));
            blue = blue + u32::from(enter_b) - u32::from(leave_b);
            green = green + u32::from(enter_g) - u32::from(leave_g);
            red = red + u32::from(enter_r) - u32::from(leave_r);
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn ffcrate_blur_bgra(
    pixels: *mut u8,
    stride: usize,
    height: usize,
    area: Rect,
    clip: Rect,
    radius: f32,
    corners: f32,
    tint: Color,
    fade: bool,
) {
    if pixels.is_null() || stride == 0 || height == 0 {
        return;
    }
    let buffer = unsafe { std::slice::from_raw_parts_mut(pixels, stride * height) };
    apply(
        buffer,
        stride,
        height,
        Backdrop {
            area,
            clip,
            radius,
            corners,
            tint,
            fade,
        },
    );
}

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
unsafe extern "C" fn ffcrate_overlay_bgra(
    pixels: *mut u8,
    stride: usize,
    width: usize,
    height: usize,
    color: Color,
) {
    let opacity = u16::from(color.a);
    let keep = 255 - opacity;
    let source = [color.b, color.g, color.r, 255].map(|value| u16::from(value) * opacity + 127);
    // AppKit supplies the premultiplied bitmap and its physical dimensions.
    let rows = unsafe { std::slice::from_raw_parts_mut(pixels, stride * height) };
    for row in rows.chunks_exact_mut(stride) {
        for pixel in row[..width * 4].chunks_exact_mut(4) {
            for channel in 0..4 {
                pixel[channel] = ((u16::from(pixel[channel]) * keep + source[channel]) / 255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_backdrop_reuses_a_filter_only_for_matching_samples() {
        let mut buffers = Buffers::default();
        let (width, height) = (36, 24);
        let area = Rect::new(0.0, 0.0, width as f32, height as f32);
        let blur = |buffers: &mut Buffers, sample: u8| {
            let mut pixels = [sample, sample, sample, 255].repeat(width * height);
            apply_with(
                buffers,
                &mut pixels,
                width * 4,
                height,
                Backdrop {
                    area,
                    clip: area,
                    radius: 14.0,
                    corners: 0.0,
                    tint: Color::rgba(0, 0, 0, 0),
                    fade: false,
                },
            );
            assert_eq!(&pixels[..4], &[sample, sample, sample, 255]);
        };
        blur(&mut buffers, 40);
        blur(&mut buffers, 90);
        blur(&mut buffers, 40);
        assert_eq!(buffers.retained.len(), 2);
        assert_eq!(buffers.retained[0].input[0], [40; 3]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn uniform_overlay_blends_premultiplied_bgra_without_touching_row_padding() {
        let mut pixels = [0, 0, 0, 0, 10, 20, 30, 255, 111, 112, 113, 114];
        unsafe {
            ffcrate_overlay_bgra(
                pixels.as_mut_ptr(),
                12,
                2,
                1,
                Color::rgba(200, 100, 50, 128),
            );
        }
        assert_eq!(
            pixels,
            [25, 50, 100, 128, 30, 60, 115, 255, 111, 112, 113, 114]
        );
    }

    #[test]
    fn blur_preserves_pixels_outside_the_clip_and_rounded_corners() {
        let original = [32, 64, 96, 255];
        let mut pixels = original.repeat(16 * 16);
        apply(
            &mut pixels,
            16 * 4,
            16,
            Backdrop {
                area: Rect::new(2.0, 2.0, 12.0, 12.0),
                clip: Rect::new(4.0, 0.0, 12.0, 16.0),
                radius: 12.0,
                corners: 5.0,
                tint: Color::rgba(160, 128, 96, 255),
                fade: false,
            },
        );
        let pixel = |x: usize, y: usize| &pixels[(y * 16 + x) * 4..][..4];
        assert_eq!(pixel(3, 7), original);
        assert_eq!(pixel(4, 2), original);
        assert_eq!(pixel(8, 7), [96, 128, 160, 255]);
        assert_eq!(pixel(14, 7), original);
    }

    #[test]
    fn downsampled_blur_reconstructs_odd_size_edges_and_mixes_neighbors() {
        let (width, height) = (403, 291);
        let mut pixels = vec![0; width * height * 4];
        for row in pixels.chunks_exact_mut(width * 4) {
            row[..200 * 4].fill(255);
        }
        let bounds = Rect::new(0.0, 0.0, width as f32, height as f32);
        apply(
            &mut pixels,
            width * 4,
            height,
            Backdrop {
                area: bounds,
                clip: bounds,
                radius: 24.0,
                corners: 0.0,
                tint: Color::rgba(0, 0, 0, 0),
                fade: false,
            },
        );
        assert_eq!(&pixels[..4], &[255; 4]);
        let boundary = (height / 2 * width + 200) * 4;
        assert!((1..255).contains(&pixels[boundary]));
        assert_eq!(&pixels[pixels.len() - 4..], &[0, 0, 0, 255]);
    }

    #[test]
    fn progressive_backdrop_softens_the_top_and_leaves_the_bottom_and_clip_clear() {
        let (width, height) = (100, 120);
        let mut pixels = [0, 0, 0, 255].repeat(width * height);
        for row in pixels.chunks_exact_mut(width * 4) {
            row[..50 * 4].fill(255);
        }
        apply(
            &mut pixels,
            width * 4,
            height,
            Backdrop {
                area: Rect::new(25.0, 10.0, 50.0, 100.0),
                clip: Rect::new(36.0, 0.0, 64.0, 120.0),
                radius: 15.0,
                corners: 0.0,
                tint: Color::rgba(0, 0, 0, 0),
                fade: true,
            },
        );
        let pixel = |x, y| &pixels[(y * width + x) * 4..][..4];
        let top = pixel(50, 10);
        let mid = pixel(50, 59);
        assert!(top[0] > mid[0] && mid[0] > 0);
        assert_eq!(top[0], top[1]);
        assert_eq!(top[1], top[2]);
        assert_eq!(pixel(50, 109), &[0, 0, 0, 255]);
        assert_eq!(pixel(50, 9), &[0, 0, 0, 255]);
        assert_eq!(pixel(35, 16), &[255, 255, 255, 255]);
    }
}
