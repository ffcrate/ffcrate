use alloc::{vec, vec::Vec};

use ffcrate_image::{Image, MAX_PIXELS};

use super::{Error, Rgba};

const MAX_FRAMES: usize = 4096;

#[derive(Clone, Debug)]
pub struct WebPFrame<'a> {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u32,
    /// Replaces the destination instead of alpha blending it.
    pub replace: bool,
    /// Restores the canvas background in the frame region before the following frame.
    pub dispose: bool,
    at_ms: u64,
    chunks: &'a [u8],
    alpha_chunk: bool,
}

impl WebPFrame<'_> {
    /// A complete still WebP that the platform image decoder can open.
    pub fn still(&self) -> Vec<u8> {
        let header = usize::from(self.alpha_chunk) * 18;
        let mut output = Vec::with_capacity(12 + header + self.chunks.len());
        output.extend_from_slice(b"RIFF");
        output.extend_from_slice(&((self.chunks.len() + header + 4) as u32).to_le_bytes());
        output.extend_from_slice(b"WEBP");
        if self.alpha_chunk {
            output.extend_from_slice(b"VP8X\x0a\x00\x00\x00\x10\x00\x00\x00");
            output.extend_from_slice(&(self.width - 1).to_le_bytes()[..3]);
            output.extend_from_slice(&(self.height - 1).to_le_bytes()[..3]);
        }
        output.extend_from_slice(self.chunks);
        output
    }
}

pub struct AnimatedWebP<'a> {
    pub width: u32,
    pub height: u32,
    pub background: Rgba,
    /// Zero means indefinite repetition.
    pub loop_count: u16,
    frames: Vec<WebPFrame<'a>>,
    duration_ms: u64,
}

impl<'a> AnimatedWebP<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        if bytes.len() < 12
            || &bytes[..4] != b"RIFF"
            || &bytes[8..12] != b"WEBP"
            || usize::try_from(u32::from_le_bytes(bytes[4..8].try_into().unwrap())).ok()
                != Some(bytes.len() - 8)
        {
            return Err(Error::Format);
        }
        let mut cursor = Chunks(&bytes[12..]);
        let (tag, metadata) = cursor.next()?.ok_or(Error::Format)?;
        if tag != b"VP8X" || metadata.len() != 10 || metadata[0] & 2 == 0 {
            return Err(Error::Format);
        }
        let width = u24(&metadata[4..]) + 1;
        let height = u24(&metadata[7..]) + 1;
        if u64::from(width) * u64::from(height) > MAX_PIXELS as u64 {
            return Err(Error::Limit);
        }
        let mut animation = Self {
            width,
            height,
            background: Rgba(0, 0, 0, 0),
            loop_count: 0,
            frames: Vec::new(),
            duration_ms: 0,
        };
        let mut has_header = false;
        while let Some((tag, body)) = cursor.next()? {
            match tag {
                b"ANIM" if !has_header && body.len() == 6 => {
                    has_header = true;
                    animation.background = Rgba(body[2], body[1], body[0], body[3]);
                    animation.loop_count = u16::from_le_bytes(body[4..6].try_into().unwrap());
                }
                b"ANMF" if has_header && body.len() >= 16 => animation.push(body)?,
                b"ANIM" | b"ANMF" => return Err(Error::Format),
                _ => {}
            }
        }
        if animation.frames.is_empty() {
            return Err(Error::Format);
        }
        Ok(animation)
    }

    fn push(&mut self, body: &'a [u8]) -> Result<(), Error> {
        if self.frames.len() == MAX_FRAMES {
            return Err(Error::Limit);
        }
        let x = u24(body) * 2;
        let y = u24(&body[3..]) * 2;
        let width = u24(&body[6..]) + 1;
        let height = u24(&body[9..]) + 1;
        let duration_ms = u24(&body[12..]);
        let flags = body[15];
        if x + width > self.width || y + height > self.height || flags & !3 != 0 {
            return Err(Error::Format);
        }
        let chunks = &body[16..];
        let mut image = Chunks(chunks);
        let mut alpha_chunk = false;
        let mut encoded = false;
        while let Some((tag, _)) = image.next()? {
            match tag {
                b"ALPH" if !alpha_chunk && !encoded => alpha_chunk = true,
                b"VP8 " if !encoded => encoded = true,
                b"VP8L" if !alpha_chunk && !encoded => encoded = true,
                b"ALPH" | b"VP8 " | b"VP8L" => return Err(Error::Format),
                _ => {}
            }
        }
        if !encoded {
            return Err(Error::Format);
        }
        self.frames.push(WebPFrame {
            x,
            y,
            width,
            height,
            duration_ms,
            replace: flags & 2 != 0,
            dispose: flags & 1 != 0,
            at_ms: self.duration_ms,
            chunks,
            alpha_chunk,
        });
        // A zero frame delay is commonly used for composition-only frames.
        self.duration_ms += u64::from(duration_ms);
        Ok(())
    }

    pub fn frames(&self) -> &[WebPFrame<'a>] {
        &self.frames
    }
    pub fn duration_ms(&self) -> u64 {
        self.duration_ms
    }

    pub fn frame_at(&self, elapsed_ms: u64) -> usize {
        if self.duration_ms == 0 {
            return self.frames.len() - 1;
        }
        if self.loop_count != 0 && elapsed_ms >= self.duration_ms * u64::from(self.loop_count) {
            return self.frames.len() - 1;
        }
        let offset = elapsed_ms % self.duration_ms;
        self.frames
            .partition_point(|frame| frame.at_ms <= offset)
            .saturating_sub(1)
    }

    /// Compose an arbitrary frame into straight RGBA using a host's still-image decoder.
    pub fn render(
        &self,
        index: usize,
        mut decode: impl FnMut(&[u8]) -> Result<Image, Error>,
    ) -> Result<Image, Error> {
        if index >= self.frames.len() {
            return Err(Error::Frame);
        }
        let Rgba(r, g, b, a) = self.background;
        let background = [r, g, b, a];
        let stride = self.width as usize * 4;
        let mut pixels = vec![0; stride * self.height as usize];
        for out in pixels.chunks_exact_mut(4) {
            out.copy_from_slice(&background);
        }
        let start = self.frames[..=index]
            .iter()
            .rposition(|frame| {
                frame.replace && frame.width == self.width && frame.height == self.height
            })
            .unwrap_or(0);
        for (frame_index, frame) in self.frames.iter().enumerate().take(index + 1).skip(start) {
            let image = decode(&frame.still())?;
            if image.width() != frame.width || image.height() != frame.height {
                return Err(Error::Decode);
            }
            let start = frame.x as usize * 4;
            let row = frame.width as usize * 4;
            for (relative_y, input) in image.pixels().chunks_exact(row).enumerate() {
                let position = (frame.y as usize + relative_y) * stride + start;
                let output = &mut pixels[position..position + row];
                if frame.dispose && frame_index != index {
                    for pixel in output.chunks_exact_mut(4) {
                        pixel.copy_from_slice(&background);
                    }
                } else if frame.replace {
                    output.copy_from_slice(input);
                } else {
                    for (dst, src) in output.chunks_exact_mut(4).zip(input.chunks_exact(4)) {
                        over(dst, src);
                    }
                }
            }
        }
        Image::rgba(self.width, self.height, pixels).map_err(|_| Error::Decode)
    }
}

struct Chunks<'a>(&'a [u8]);

impl<'a> Chunks<'a> {
    fn next(&mut self) -> Result<Option<(&'a [u8; 4], &'a [u8])>, Error> {
        if self.0.is_empty() {
            return Ok(None);
        }
        let header = self.0.get(..8).ok_or(Error::Format)?;
        let size = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
        let end = 8usize.checked_add(size).ok_or(Error::Limit)?;
        let body = self.0.get(8..end).ok_or(Error::Format)?;
        self.0 = self
            .0
            .get(end.checked_add(size % 2).ok_or(Error::Limit)?..)
            .ok_or(Error::Format)?;
        Ok(Some((header[..4].try_into().unwrap(), body)))
    }
}

fn u24(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0])
}

fn over(dst: &mut [u8], src: &[u8]) {
    let source_alpha = u32::from(src[3]);
    let dest_alpha = u32::from(dst[3]);
    let source = source_alpha * 255;
    let dest = dest_alpha * (255 - source_alpha);
    let alpha = source + dest;
    if alpha == 0 {
        dst.fill(0);
        return;
    }
    for (out, input) in dst[..3].iter_mut().zip(src) {
        *out = ((u32::from(*input) * source + u32::from(*out) * dest + alpha / 2) / alpha) as u8;
    }
    dst[3] = ((alpha + 127) / 255) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn riff_chunk(out: &mut Vec<u8>, tag: &[u8; 4], bytes: &[u8]) {
        out.extend_from_slice(tag);
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(bytes);
        if bytes.len() % 2 != 0 {
            out.push(0);
        }
    }

    #[test]
    fn duration_blend_dispose_and_frame_selection() {
        let mut bytes = b"RIFF\x00\x00\x00\x00WEBP".to_vec();
        riff_chunk(&mut bytes, b"VP8X", &[0x12, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        riff_chunk(&mut bytes, b"ANIM", &[0, 0, 255, 255, 2, 0]);
        for (color, flags) in [(0, 2), (1, 1), (2, 0)] {
            let mut frame = vec![0; 16];
            frame[12] = 50;
            frame[15] = flags;
            riff_chunk(&mut frame, b"VP8L", &[color]);
            riff_chunk(&mut bytes, b"ANMF", &frame);
        }
        let length = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&length.to_le_bytes());
        let stream = AnimatedWebP::parse(&bytes).unwrap();
        assert_eq!(stream.frame_at(155), 0);
        assert_eq!(stream.frame_at(301), 2);
        let decode = |packet: &[u8]| {
            assert_eq!(&packet[..4], b"RIFF");
            let pixels = match packet[20] {
                0 => [0, 0, 255, 255],
                1 => [0, 255, 0, 128],
                _ => [0, 0, 0, 0],
            };
            Image::rgba(1, 1, pixels.to_vec()).map_err(|_| Error::Decode)
        };
        assert_eq!(
            stream.render(1, decode).unwrap().pixels(),
            &[0, 128, 127, 255]
        );
        assert_eq!(
            stream.render(2, decode).unwrap().pixels(),
            &[255, 0, 0, 255]
        );
    }
}
