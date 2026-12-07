//! Bounded raster assets for Lottie compositions.
use alloc::{format, string::String, vec, vec::Vec};

use ffcrate_image::Image;

use super::{Error, gzip};

const MAX_FRAME_PIXELS: usize = 4_194_304;
const MAX_BYTES: usize = 8 * 1024 * 1024;
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

pub(super) struct RasterAsset {
    pub uri: String,
    pub raster: Option<Image>,
}

impl RasterAsset {
    pub fn data_uri(value: &str) -> Option<Self> {
        let (mime, payload) = value.strip_prefix("data:")?.split_once(";base64,")?;
        let bytes = decode64(payload)?;
        (media_type(&bytes)? == mime).then(|| Self {
            uri: encode_uri(mime, &bytes),
            raster: decode_png(&bytes).ok(),
        })
    }

    pub fn bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_BYTES {
            return None;
        }
        Some(Self {
            uri: encode_uri(media_type(bytes)?, bytes),
            raster: decode_png(bytes).ok(),
        })
    }

    pub fn decoded(image: Image) -> Option<Self> {
        if image.pixels().len() > MAX_BYTES {
            return None;
        }
        Some(Self {
            uri: encode_uri("image/png", &image.encode_png()),
            raster: Some(image),
        })
    }
}

fn media_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(PNG) {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

fn encode_uri(mime: &str, bytes: &[u8]) -> String {
    let mut out = format!("data:{mime};base64,");
    out.reserve(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = chunk.get(1).copied().unwrap_or(0);
        let c = chunk.get(2).copied().unwrap_or(0);
        out.push(B64[(a >> 2) as usize] as char);
        out.push(B64[((a & 3) << 4 | b >> 4) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64[((b & 15) << 2 | c >> 6) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[(c & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn decode64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if text.len() > MAX_BYTES.div_ceil(3) * 4 {
        return None;
    }
    let mut output = Vec::with_capacity(text.len() / 4 * 3);
    let mut buffer = 0u32;
    let mut bits = 0;
    for character in text.trim_end_matches('=').bytes() {
        let value = match character {
            b'A'..=b'Z' => character - b'A',
            b'a'..=b'z' => character - b'a' + 26,
            b'0'..=b'9' => character - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push((buffer >> bits) as u8);
        }
    }
    (bits < 6 && buffer & ((1 << bits) - 1) == 0 && output.len() <= MAX_BYTES).then_some(output)
}

struct Header {
    width: usize,
    height: usize,
    channels: usize,
    depth: usize,
    color: u8,
    interlace: bool,
}

impl Header {
    fn parse(value: &[u8]) -> Result<Self, Error> {
        if value.len() != 13 || value[10..12] != [0, 0] || value[12] > 1 {
            return Err(Error::Format);
        }
        let width = word(value, 0)?;
        let height = word(value, 4)?;
        let depth = usize::from(value[8]);
        let color = value[9];
        let channels = match (color, depth) {
            (0, 1 | 2 | 4 | 8 | 16) | (3, 1 | 2 | 4 | 8) => 1,
            (2, 8 | 16) => 3,
            (4, 8 | 16) => 2,
            (6, 8 | 16) => 4,
            _ => return Err(Error::Format),
        };
        if width == 0
            || height == 0
            || width
                .checked_mul(height)
                .is_none_or(|area| area > MAX_FRAME_PIXELS)
        {
            return Err(Error::Limit);
        }
        Ok(Self {
            width,
            height,
            channels,
            depth,
            color,
            interlace: value[12] == 1,
        })
    }
}

fn decode_png(input: &[u8]) -> Result<Image, Error> {
    let mut input = input.strip_prefix(PNG).ok_or(Error::Format)?;
    let mut compressed = Vec::new();
    let mut palette = &[][..];
    let mut transparency = &[][..];
    let mut header = None;
    loop {
        let length = word(input, 0)?;
        let (chunk, tail) = input
            .split_at_checked(length.checked_add(12).ok_or(Error::Format)?)
            .ok_or(Error::Format)?;
        let name = &chunk[4..8];
        let data = &chunk[8..8 + length];
        if gzip::crc32(&chunk[4..8 + length]) != word(chunk, 8 + length)? as u32 {
            return Err(Error::Format);
        }
        match name {
            b"IHDR" if header.is_none() => header = Some(Header::parse(data)?),
            _ if header.is_none() => return Err(Error::Format),
            b"PLTE" if length != 0 && length <= 768 && length % 3 == 0 => palette = data,
            b"tRNS" if length <= 256 => transparency = data,
            b"IDAT" => {
                if compressed.len() + length > MAX_BYTES {
                    return Err(Error::Limit);
                }
                compressed.extend(data);
            }
            b"IEND" if length == 0 => break,
            _ if name[0].is_ascii_uppercase() => return Err(Error::Format),
            _ => {}
        }
        input = tail;
    }
    let header = header.ok_or(Error::Format)?;
    let passes = if header.interlace {
        &ADAM7[..]
    } else {
        &[[0, 0, 1, 1]][..]
    };
    let bits = header.depth * header.channels;
    let dimensions = |[x, y, dx, dy]: [usize; 4]| {
        (
            header.width.saturating_sub(x).div_ceil(dx),
            header.height.saturating_sub(y).div_ceil(dy),
        )
    };
    let scan_bytes = |cols: usize| (cols * bits).div_ceil(8);
    let length = passes
        .iter()
        .map(|&pass| {
            let (cols, rows) = dimensions(pass);
            if cols == 0 {
                0
            } else {
                rows * (1 + scan_bytes(cols))
            }
        })
        .sum();
    let mut data = inflate_zlib(&compressed, length)?;
    let mut output = vec![0; header.width * header.height * 4];
    let mut offset = 0;
    for &pass @ [left, top, dx, dy] in passes {
        let (cols, rows) = dimensions(pass);
        if cols == 0 || rows == 0 {
            continue;
        }
        let stride = scan_bytes(cols);
        let mut previous = vec![0; stride];
        for row in 0..rows {
            let (filter, scan) = data[offset..offset + stride + 1].split_first_mut().unwrap();
            unfilter(scan, &previous, bits.div_ceil(8), *filter)?;
            for col in 0..cols {
                let index = 4 * ((top + row * dy) * header.width + left + col * dx);
                output[index..index + 4].copy_from_slice(&pixel(
                    &header,
                    scan,
                    col,
                    palette,
                    transparency,
                )?);
            }
            previous.copy_from_slice(scan);
            offset += stride + 1;
        }
    }
    Image::rgba(header.width as u32, header.height as u32, output).map_err(|_| Error::Decode)
}

const ADAM7: [[usize; 4]; 7] = [
    [0, 0, 8, 8],
    [4, 0, 8, 8],
    [0, 4, 4, 8],
    [2, 0, 4, 4],
    [0, 2, 2, 4],
    [1, 0, 2, 2],
    [0, 1, 1, 2],
];

fn word(bytes: &[u8], offset: usize) -> Result<usize, Error> {
    let value = bytes.get(offset..offset + 4).ok_or(Error::Format)?;
    Ok(u32::from_be_bytes(value.try_into().unwrap()) as usize)
}

fn inflate_zlib(input: &[u8], length: usize) -> Result<Vec<u8>, Error> {
    if input.len() < 6
        || input[0] & 15 != 8
        || input[0] >> 4 > 7
        || input[1] & 32 != 0
        || u16::from_be_bytes([input[0], input[1]]) % 31 != 0
    {
        return Err(Error::Format);
    }
    let end = input.len() - 4;
    let data = gzip::deflate(&input[2..end], length, MAX_FRAME_PIXELS * 9)?;
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in &data {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    if word(input, end)? != ((b << 16) | a) as usize {
        return Err(Error::Format);
    }
    Ok(data)
}

fn unfilter(scan: &mut [u8], previous: &[u8], pixel: usize, filter: u8) -> Result<(), Error> {
    for index in 0..scan.len() {
        let left = index.checked_sub(pixel).map_or(0, |i| scan[i]);
        let up = previous[index];
        let corner = index.checked_sub(pixel).map_or(0, |i| previous[i]);
        let value = match filter {
            0 => 0,
            1 => left,
            2 => up,
            3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
            4 => {
                let (a, b, c) = (i16::from(left), i16::from(up), i16::from(corner));
                let p = a + b - c;
                let (da, db, dc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                if da <= db && da <= dc {
                    left
                } else if db <= dc {
                    up
                } else {
                    corner
                }
            }
            _ => return Err(Error::Format),
        };
        scan[index] = scan[index].wrapping_add(value);
    }
    Ok(())
}

fn pixel(
    header: &Header,
    scan: &[u8],
    index: usize,
    palette: &[u8],
    transparency: &[u8],
) -> Result<[u8; 4], Error> {
    let maximum = (1_u32 << header.depth) - 1;
    let sample = |channel: usize| {
        let bit = (index * header.channels + channel) * header.depth;
        let byte = bit / 8;
        if header.depth == 16 {
            u16::from_be_bytes([scan[byte], scan[byte + 1]])
        } else {
            u16::from(scan[byte] >> (8 - (bit % 8) - header.depth)) & maximum as u16
        }
    };
    let channel = |index| (u32::from(sample(index)) * 255 / maximum) as u8;
    let transparent = |index: usize| {
        transparency
            .get(index * 2..index * 2 + 2)
            .is_some_and(|key| u16::from_be_bytes(key.try_into().unwrap()) == sample(index))
    };
    let alpha = |clear| if clear { 0 } else { 255 };
    Ok(match header.color {
        0 => [channel(0), channel(0), channel(0), alpha(transparent(0))],
        2 => [
            channel(0),
            channel(1),
            channel(2),
            alpha((0..3).all(transparent)),
        ],
        3 => {
            let index = usize::from(sample(0));
            let color = palette.get(index * 3..index * 3 + 3).ok_or(Error::Format)?;
            [
                color[0],
                color[1],
                color[2],
                transparency.get(index).copied().unwrap_or(255),
            ]
        }
        4 => [channel(0), channel(0), channel(0), channel(1)],
        6 => [channel(0), channel(1), channel(2), channel(3)],
        _ => return Err(Error::Format),
    })
}
