use crate::Image;
use alloc::vec::Vec;

pub(crate) fn encode(image: &Image) -> Vec<u8> {
    let line = image.width() as usize * 4;
    let mut scans = Vec::with_capacity(image.pixels().len() + image.height() as usize);
    for row in image.pixels().chunks_exact(line) {
        scans.push(0);
        scans.extend_from_slice(row);
    }
    let mut zlib = Vec::with_capacity(scans.len() + 16 + scans.len().div_ceil(65_535) * 5);
    zlib.extend([0x78, 0x01]);
    let mut blocks = scans.chunks(65_535).peekable();
    while let Some(block) = blocks.next() {
        zlib.push(u8::from(blocks.peek().is_none()));
        let len = block.len() as u16;
        zlib.extend(len.to_le_bytes());
        zlib.extend((!len).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    let (mut a, mut b) = (1_u32, 0_u32);
    for &byte in &scans {
        a = (a + byte as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    zlib.extend((b << 16 | a).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 57);
    png.extend(b"\x89PNG\r\n\x1a\n");
    let mut header = [0; 13];
    header[..4].copy_from_slice(&image.width().to_be_bytes());
    header[4..8].copy_from_slice(&image.height().to_be_bytes());
    header[8..10].copy_from_slice(&[8, 6]); // RGBA, 8 bits per channel.
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &zlib);
    chunk(&mut png, b"IEND", &[]);
    png
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], bytes: &[u8]) {
    out.extend((bytes.len() as u32).to_be_bytes());
    out.extend(kind);
    out.extend(bytes);
    let mut crc = u32::MAX;
    for &byte in kind.iter().chain(bytes) {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (0_u32.wrapping_sub(crc & 1)));
        }
    }
    out.extend((!crc).to_be_bytes());
}
