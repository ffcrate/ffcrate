use std::{fs::File, io::Read, path::Path};

use super::{Config, PACKAGE_LIMIT, Version, io_error};

#[derive(Clone)]
pub(super) struct Release {
    pub version: Version,
    pub expires: u64,
    pub length: u64,
    pub digest: [u8; 32],
    pub url: String,
}

pub(super) fn name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 160
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
}

pub(super) fn https(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?']).next().unwrap_or("");
    !authority.is_empty()
        && !authority.contains('@')
        && value.len() <= 4096
        && value
            .bytes()
            .all(|c| c.is_ascii_graphic() && !matches!(c, b'\\' | b'#'))
}

pub(super) fn hex(value: &str) -> Option<Vec<u8>> {
    let digits = value.as_bytes();
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    let digit = |value: u8| (value as char).to_digit(16).map(|n| n as u8);
    digits
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| Some(digit(pair[0])? * 16 + digit(pair[1])?))
        .collect()
}

pub(super) fn read(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(io_error)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() as u64 > limit {
        return Err("index exceeds the size limit".into());
    }
    Ok(bytes)
}

pub(super) fn envelope(bytes: &[u8]) -> Result<(Vec<u8>, &[u8]), String> {
    let fields = bytes
        .strip_prefix(b"FFCRATE-OTA-1\n")
        .ok_or("invalid update index header")?;
    let newline = fields
        .iter()
        .position(|byte| *byte == b'\n')
        .ok_or("index signature is missing")?;
    let (signature, body) = fields.split_at(newline);
    let signature = std::str::from_utf8(signature)
        .ok()
        .and_then(hex)
        .ok_or("invalid signature encoding")?;
    if !matches!(signature.len(), 256 | 384 | 512) {
        return Err("invalid signature length".into());
    }
    Ok((signature, &body[1..]))
}

pub(super) fn release(
    body: &[u8],
    config: &Config,
    target: &str,
    at: u64,
) -> Result<Release, String> {
    let text = std::str::from_utf8(body).map_err(|_| "invalid index encoding")?;
    let mut rows = text.lines();
    if field(&mut rows, "app=")? != config.application
        || field(&mut rows, "channel=")? != config.channel
    {
        return Err("index targets a different application or channel".into());
    }
    let version: Version = field(&mut rows, "version=")?.parse()?;
    let expires: u64 = field(&mut rows, "expires=")?
        .parse()
        .map_err(|_| "invalid index expiration")?;
    if expires <= at {
        return Err("index expired".into());
    }
    let mut selected = None;
    let mut seen = Vec::new();
    for row in rows {
        let parts: Vec<_> = row
            .strip_prefix("package=")
            .ok_or("invalid package record")?
            .split_ascii_whitespace()
            .collect();
        let [arch, length, digest, url] = parts.as_slice() else {
            return Err("invalid package record".into());
        };
        if !name(arch) || !https(url) || seen.contains(arch) {
            return Err("invalid or repeated package target".into());
        }
        seen.push(*arch);
        let length = length
            .parse::<u64>()
            .ok()
            .filter(|size| (1..=PACKAGE_LIMIT).contains(size))
            .ok_or("invalid package size")?;
        let digest = hex(digest)
            .and_then(|digest| digest.try_into().ok())
            .ok_or("invalid package digest")?;
        if *arch == target {
            selected = Some(Release {
                version,
                expires,
                length,
                digest,
                url: (*url).to_owned(),
            });
        }
    }
    selected.ok_or_else(|| format!("index contains no package for {target}"))
}

fn field<'a>(rows: &mut impl Iterator<Item = &'a str>, prefix: &str) -> Result<&'a str, String> {
    rows.next()
        .and_then(|line| line.strip_prefix(prefix))
        .ok_or_else(|| format!("missing index field {prefix}"))
}
