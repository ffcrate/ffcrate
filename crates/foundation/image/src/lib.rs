//! Transform caller-owned, decoded RGBA8 pixels.
#![no_std]
extern crate alloc;

use alloc::{vec, vec::Vec};

mod png;

#[cfg(feature = "svg")]
extern crate std;
#[cfg(feature = "svg")]
pub mod svg;

pub const MAX_PIXELS: usize = 16_777_216;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Turn {
    Clockwise,
    Half,
    CounterClockwise,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Filter {
    Nearest,
    Bilinear,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Dimensions,
    Length,
    OutsideImage,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Image {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Image {
    pub fn rgba(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, Error> {
        if pixels.len() != bytes(width, height)? {
            return Err(Error::Length);
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub const fn width(&self) -> u32 {
        self.width
    }
    pub const fn height(&self) -> u32 {
        self.height
    }
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }

    pub fn crop(&self, area: Crop) -> Result<Self, Error> {
        let length = bytes(area.width, area.height)?;
        if area
            .x
            .checked_add(area.width)
            .is_none_or(|end| end > self.width)
            || area
                .y
                .checked_add(area.height)
                .is_none_or(|end| end > self.height)
        {
            return Err(Error::OutsideImage);
        }
        let mut pixels = Vec::with_capacity(length);
        for y in area.y..area.y + area.height {
            let start = self.index(area.x, y);
            pixels.extend_from_slice(&self.pixels[start..start + area.width as usize * 4]);
        }
        Self::rgba(area.width, area.height, pixels)
    }

    pub fn rotate(&self, turn: Turn) -> Self {
        let (width, height) = if turn == Turn::Half {
            (self.width, self.height)
        } else {
            (self.height, self.width)
        };
        let mut pixels = vec![0; self.pixels.len()];
        for (index, out) in pixels.chunks_exact_mut(4).enumerate() {
            let x = index as u32 % width;
            let y = index as u32 / width;
            let (x, y) = match turn {
                Turn::Clockwise => (y, self.height - 1 - x),
                Turn::Half => (self.width - 1 - x, self.height - 1 - y),
                Turn::CounterClockwise => (self.width - 1 - y, x),
            };
            out.copy_from_slice(self.pixel(x, y));
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn flip(&self, horizontal: bool, vertical: bool) -> Self {
        let mut pixels = vec![0; self.pixels.len()];
        for (index, out) in pixels.chunks_exact_mut(4).enumerate() {
            let x = index as u32 % self.width;
            let y = index as u32 / self.width;
            let x = if horizontal { self.width - 1 - x } else { x };
            let y = if vertical { self.height - 1 - y } else { y };
            out.copy_from_slice(self.pixel(x, y));
        }
        Self {
            width: self.width,
            height: self.height,
            pixels,
        }
    }

    pub fn resize(&self, width: u32, height: u32, filter: Filter) -> Result<Self, Error> {
        let mut pixels = vec![0; bytes(width, height)?];
        for (index, out) in pixels.chunks_exact_mut(4).enumerate() {
            let x = index as u32 % width;
            let y = index as u32 / width;
            let sx = source_coordinate(x, width, self.width);
            let sy = source_coordinate(y, height, self.height);
            match filter {
                Filter::Nearest => {
                    out.copy_from_slice(self.pixel((sx + 0.5) as u32, (sy + 0.5) as u32))
                }
                Filter::Bilinear => out.copy_from_slice(&self.bilinear(sx, sy)),
            }
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn fit(&self, max_width: u32, max_height: u32, filter: Filter) -> Result<Self, Error> {
        if max_width == 0 || max_height == 0 {
            return Err(Error::Dimensions);
        }
        let scale = (max_width as f64 / self.width as f64)
            .min(max_height as f64 / self.height as f64)
            .min(1.0);
        self.resize(
            ((self.width as f64 * scale + 0.5) as u32).max(1),
            ((self.height as f64 * scale + 0.5) as u32).max(1),
            filter,
        )
    }

    /// Encode straight-alpha pixels as an RGBA PNG. No platform codec is required.
    pub fn encode_png(&self) -> Vec<u8> {
        png::encode(self)
    }

    fn index(&self, x: u32, y: u32) -> usize {
        ((y * self.width + x) * 4) as usize
    }

    fn pixel(&self, x: u32, y: u32) -> &[u8] {
        let start = self.index(x, y);
        &self.pixels[start..start + 4]
    }

    fn bilinear(&self, x: f64, y: f64) -> [u8; 4] {
        let ix = x as u32;
        let iy = y as u32;
        let nx = (ix + 1).min(self.width - 1);
        let ny = (iy + 1).min(self.height - 1);
        let fx = x - ix as f64;
        let fy = y - iy as f64;
        let samples = [
            (self.pixel(ix, iy), (1.0 - fx) * (1.0 - fy)),
            (self.pixel(nx, iy), fx * (1.0 - fy)),
            (self.pixel(ix, ny), (1.0 - fx) * fy),
            (self.pixel(nx, ny), fx * fy),
        ];
        let mut color = [0.0; 3];
        let mut alpha = 0.0;
        for (pixel, weight) in samples {
            let weight = pixel[3] as f64 * weight;
            alpha += weight;
            for (out, channel) in color.iter_mut().zip(pixel) {
                *out += *channel as f64 * weight;
            }
        }
        if alpha <= 0.0 {
            return [0; 4];
        }
        [
            (color[0] / alpha + 0.5) as u8,
            (color[1] / alpha + 0.5) as u8,
            (color[2] / alpha + 0.5) as u8,
            (alpha + 0.5) as u8,
        ]
    }
}

fn bytes(width: u32, height: u32) -> Result<usize, Error> {
    (width as usize)
        .checked_mul(height as usize)
        .filter(|&value| value > 0 && value <= MAX_PIXELS)
        .map(|value| value * 4)
        .ok_or(Error::Dimensions)
}

fn source_coordinate(index: u32, target: u32, source: u32) -> f64 {
    ((index as f64 + 0.5) * source as f64 / target as f64 - 0.5).clamp(0.0, source as f64 - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crop_and_rotation_use_pixel_bounds() {
        let image = Image::rgba(2, 1, vec![1, 0, 0, 255, 2, 0, 0, 255]).unwrap();
        assert_eq!(image.rotate(Turn::Clockwise).height(), 2);
        assert_eq!(
            image.rotate(Turn::CounterClockwise).pixels(),
            &[2, 0, 0, 255, 1, 0, 0, 255]
        );
        assert_eq!(
            image
                .crop(Crop {
                    x: 1,
                    y: 0,
                    width: 1,
                    height: 1
                })
                .unwrap()
                .pixels(),
            &[2, 0, 0, 255]
        );
        assert_eq!(
            image.crop(Crop {
                x: u32::MAX,
                y: 0,
                width: 1,
                height: 1
            }),
            Err(Error::OutsideImage)
        );
    }
    #[test]
    fn interpolation_does_not_bleed_the_color_of_transparent_pixels() {
        let image = Image::rgba(2, 1, vec![255, 0, 0, 0, 0, 255, 0, 255]).unwrap();
        let resized = image.resize(1, 1, Filter::Bilinear).unwrap();
        assert_eq!(resized.pixels(), &[0, 255, 0, 128]);
    }
}
