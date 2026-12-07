use crate::MAX_PACKET_BYTES;
use alloc::{string::String, vec::Vec};

// Keep the envelope independent of locale and native string escaping. The fields
// can contain arbitrary Unicode, separators and line breaks.
const HEX: &[u8; 16] = b"0123456789abcdef";

fn push_hex(out: &mut String, bytes: &[u8]) {
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 15) as usize] as char);
    }
}

pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    push_hex(&mut out, bytes);
    out
}

pub fn unhex(field: &str) -> Option<Vec<u8>> {
    if !field.len().is_multiple_of(2) {
        return None;
    }
    field
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let hi = (pair[0] as char).to_digit(16)? as u8;
            let lo = (pair[1] as char).to_digit(16)? as u8;
            Some(hi << 4 | lo)
        })
        .collect()
}

pub fn packet(name: &str, fields: &[String]) -> String {
    let mut out = String::from(name);
    for field in fields {
        out.push('\t');
        push_hex(&mut out, field.as_bytes());
    }
    out
}

pub fn read(packet: &str) -> Option<(&str, Vec<String>)> {
    if packet.len() > MAX_PACKET_BYTES {
        return None;
    }
    let mut fields = packet.split('\t');
    let name = fields.next()?;
    let fields = fields
        .map(|field| String::from_utf8(unhex(field)?).ok())
        .collect::<Option<Vec<_>>>()?;
    Some((name, fields))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decoder_preserves_empty_and_unicode_arguments_and_rejects_bad_packets() {
        let fields = [String::from("строка\tнулевая\0"), String::new()];
        assert_eq!(
            read(&packet("example", &fields)),
            Some(("example", fields.to_vec()))
        );
        for malformed in ["example\t4", "example\tez", "example\tff"] {
            assert!(read(malformed).is_none());
        }
    }
}
