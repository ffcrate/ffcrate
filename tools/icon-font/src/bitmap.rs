use std::collections::BTreeMap;

#[derive(Clone)]
pub struct Bitmap {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) pixels: Vec<[u8; 4]>,
}

type Pixel = [u8; 4];
type Corner = (i32, i32);
pub(crate) type Contours = Vec<Vec<(i16, i16)>>;

impl Bitmap {
    pub fn rgba(width: usize, height: usize, pixels: Vec<[u8; 4]>) -> Result<Self, String> {
        if width == 0
            || height == 0
            || width > 2048
            || height > 2048
            || pixels.len() != width * height
        {
            return Err("expected a bitmap of at most 2048 × 2048 pixels".into());
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub(crate) fn blank(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![[0; 4]; width * height],
        }
    }

    /// A portable opaque preview with a neutral checkerboard behind transparent pixels.
    pub fn preview_bmp(&self) -> Vec<u8> {
        let row = (self.width * 3).next_multiple_of(4);
        let mut bytes = vec![0; 54 + row * self.height];
        bytes[..2].copy_from_slice(b"BM");
        let file_size = bytes.len() as u32;
        for (index, word) in [
            (2, file_size),
            (10, 54),
            (14, 40),
            (18, self.width as u32),
            (22, self.height as u32),
            (34, (row * self.height) as u32),
        ] {
            bytes[index..index + 4].copy_from_slice(&word.to_le_bytes());
        }
        bytes[26] = 1;
        bytes[28] = 24;
        for y in 0..self.height {
            for x in 0..self.width {
                let [r, g, b, a] = self.pixels[y * self.width + x];
                let a = u32::from(a);
                let background = if (x / 24 + y / 24).is_multiple_of(2) {
                    244
                } else {
                    230
                };
                let p = 54 + (self.height - y - 1) * row + x * 3;
                for (channel, value) in bytes[p..p + 3].iter_mut().zip([b, g, r]) {
                    *channel = ((a * u32::from(value) + (255 - a) * background) / 255) as u8;
                }
            }
        }
        bytes
    }

    pub(crate) fn outline(&self, units: u16, infer_background: bool) -> Result<Contours, String> {
        let paper = infer_background.then(|| self.opaque_background()).flatten();
        let solid = |x: i32, y: i32| {
            x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height && {
                let pixel = self.pixels[y as usize * self.width + x as usize];
                pixel[3] >= 64 && paper.is_none_or(|color| color_distance(color, pixel) >= 42)
            }
        };
        let mut edges = BTreeMap::<Corner, Vec<Corner>>::new();
        let mut min = (self.width as i32, self.height as i32);
        let mut max = (0, 0);
        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                if !solid(x, y) {
                    continue;
                }
                min = (min.0.min(x), min.1.min(y));
                max = (max.0.max(x + 1), max.1.max(y + 1));
                for (neighbor, from, into) in [
                    ((x, y - 1), (x, y), (x + 1, y)),
                    ((x + 1, y), (x + 1, y), (x + 1, y + 1)),
                    ((x, y + 1), (x + 1, y + 1), (x, y + 1)),
                    ((x - 1, y), (x, y + 1), (x, y)),
                ] {
                    if !solid(neighbor.0, neighbor.1) {
                        edges.entry(from).or_default().push(into);
                    }
                }
            }
        }
        if edges.is_empty() {
            return Err("no visible outline in the artwork".into());
        }
        let width = f64::from(units);
        let scale = width * 0.82 / f64::from((max.0 - min.0).max(max.1 - min.1));
        let (center_x, center_y) = (
            f64::from(min.0 + max.0) / 2.0,
            f64::from(min.1 + max.1) / 2.0,
        );
        let mut result = Vec::new();
        while let Some((&first, _)) = edges.first_key_value() {
            let mut poly = vec![first];
            let mut at = first;
            let mut incoming = None;
            loop {
                let choices = edges.get_mut(&at).ok_or("unclosed raster boundary")?;
                // At a diagonal contact, a clockwise turn separates the two contours.
                let best = incoming.map_or(0, |before| {
                    choices
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, next)| match (direction(at, **next) - before + 4) % 4 {
                            1 => 0,
                            0 => 1,
                            3 => 2,
                            _ => 3,
                        })
                        .unwrap()
                        .0
                });
                let next = choices.swap_remove(best);
                if choices.is_empty() {
                    edges.remove(&at);
                }
                if next == first {
                    break;
                }
                incoming = Some(direction(at, next));
                poly.push(next);
                at = next;
            }
            let mut simplified = simplify(&poly)
                .into_iter()
                .map(|(x, y)| {
                    (
                        ((f64::from(x) - center_x) * scale + width / 2.0).round() as i16,
                        ((center_y - f64::from(y)) * scale + width * 0.39).round() as i16,
                    )
                })
                .collect::<Vec<_>>();
            simplified.dedup();
            if simplified.len() >= 3 {
                result.push(simplified);
            }
        }
        let points = result.iter().map(Vec::len).sum::<usize>();
        if points == 0 || points > 60000 || result.len() > i16::MAX as usize {
            return Err("outline is empty or too detailed for a single TrueType glyph".into());
        }
        Ok(result)
    }

    fn opaque_background(&self) -> Option<Pixel> {
        let (mut left, mut top, mut right, mut bottom) = (self.width, self.height, 0, 0);
        for (index, _) in self
            .pixels
            .iter()
            .enumerate()
            .filter(|(_, pixel)| pixel[3] >= 224)
        {
            let (x, y) = (index % self.width, index / self.width);
            (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x), bottom.max(y));
        }
        if left >= right || top >= bottom {
            return None;
        }
        let pixel = |x, y| self.pixels[y * self.width + x];
        let sample = pixel(left, top);
        if [(right, top), (left, bottom), (right, bottom)]
            .into_iter()
            .any(|(x, y)| pixel(x, y)[3] < 224 || color_distance(sample, pixel(x, y)) > 18)
        {
            return None;
        }
        let mut contrasting = false;
        for row in self
            .pixels
            .chunks_exact(self.width)
            .take(bottom + 1)
            .skip(top)
        {
            for &pixel in &row[left..=right] {
                if pixel[3] < 224 {
                    return None;
                }
                contrasting |= color_distance(sample, pixel) >= 42;
            }
        }
        contrasting.then_some(sample)
    }
}

fn color_distance(a: Pixel, b: Pixel) -> u8 {
    a[0].abs_diff(b[0])
        .max(a[1].abs_diff(b[1]))
        .max(a[2].abs_diff(b[2]))
}

fn direction(a: Corner, b: Corner) -> i32 {
    match (b.0 - a.0, b.1 - a.1) {
        (1, 0) => 0,
        (0, 1) => 1,
        (-1, 0) => 2,
        _ => 3,
    }
}

fn simplify(points: &[Corner]) -> Vec<Corner> {
    let mut corners = Vec::new();
    for i in 0..points.len() {
        let a = points[(i + points.len() - 1) % points.len()];
        let b = points[i];
        let c = points[(i + 1) % points.len()];
        if direction(a, b) != direction(b, c) {
            corners.push(b);
        }
    }
    if corners.len() <= 4 {
        return corners;
    }
    let first = corners[0];
    let opposite = (1..corners.len())
        .max_by_key(|&i| {
            let (x, y) = corners[i];
            (x - first.0).pow(2) + (y - first.1).pow(2)
        })
        .unwrap();
    corners.push(first);
    let last = corners.len() - 1;
    let mut keep = vec![false; corners.len()];
    keep[0] = true;
    keep[opposite] = true;
    let mut ranges = vec![(0, opposite), (opposite, last)];
    while let Some((from, to)) = ranges.pop() {
        if to <= from + 1 {
            continue;
        }
        let start = corners[from];
        let end = corners[to];
        let (dx, dy) = (f64::from(end.0 - start.0), f64::from(end.1 - start.1));
        let length = (dx * dx + dy * dy).max(1.0);
        let distance = |&(x, y): &Corner| {
            let (x, y) = (f64::from(x - start.0), f64::from(y - start.1));
            let fraction = ((x * dx + y * dy) / length).clamp(0.0, 1.0);
            (x - fraction * dx).powi(2) + (y - fraction * dy).powi(2)
        };
        let (index, error) = corners[from + 1..to]
            .iter()
            .map(distance)
            .enumerate()
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .unwrap();
        if error > 0.55 {
            // Under one source pixel, including on diagonal stair-steps.
            let index = from + 1 + index;
            keep[index] = true;
            ranges.extend([(from, index), (index, to)]);
        }
    }
    corners
        .into_iter()
        .zip(keep)
        .filter_map(|(point, keep)| keep.then_some(point))
        .collect()
}

/// Read Windows BMP3/BMP4 data in common uncompressed 24- and 32-bit layouts.
pub fn bmp(bytes: &[u8]) -> Result<Bitmap, String> {
    let invalid = || "expected an uncompressed 24- or 32-bit BMP".to_string();
    let word = |offset: usize| {
        bytes
            .get(offset..offset + 4)
            .and_then(|v| v.try_into().ok())
            .map(u32::from_le_bytes)
            .ok_or_else(invalid)
    };
    if bytes.get(..2) != Some(b"BM")
        || word(14)? < 40
        || !matches!(word(30)?, 0 | 3)
        || bytes.get(26) != Some(&1)
    {
        return Err(invalid());
    }
    let width = word(18)? as usize;
    let height = word(22)? as i32;
    let tall = height.unsigned_abs() as usize;
    let bpp = *bytes.get(28).ok_or_else(invalid)? as usize / 8;
    if width == 0 || tall == 0 || width > 2048 || tall > 2048 || !matches!(bpp, 3 | 4) {
        return Err(invalid());
    }
    if word(30)? == 3 && (bpp != 4 || [word(54)?, word(58)?, word(62)?] != [0xff0000, 0xff00, 0xff])
    {
        return Err(invalid());
    }
    let stride = (width * bpp).next_multiple_of(4);
    let start = word(10)? as usize;
    let data = bytes
        .get(start..)
        .and_then(|rows| rows.get(..stride * tall))
        .ok_or_else(invalid)?;
    let alpha = bpp == 4
        && (word(14)? >= 56 && word(66)? == 0xff000000
            || data.iter().skip(3).step_by(4).any(|byte| *byte != 0));
    let mut rgba = Bitmap::blank(width, tall);
    for y in 0..tall {
        let scan = if height < 0 { y } else { tall - 1 - y };
        for x in 0..width {
            let p = scan * stride + x * bpp;
            rgba.pixels[y * width + x] = [
                data[p + 2],
                data[p + 1],
                data[p],
                if alpha { data[p + 3] } else { 255 },
            ];
        }
    }
    Ok(rgba)
}
