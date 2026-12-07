use alloc::{
    collections::BTreeMap,
    string::{String, ToString},
    vec::Vec,
};

use super::{
    Error, Lottie, gzip,
    json::{self, Json},
    theme,
};

const MAX_ARCHIVE: usize = 32 * 1024 * 1024;
const MAX_MEMBER: usize = 8 * 1024 * 1024;

/// A bounded ZIP archive with stored or deflate-compressed members.
/// Members are read by archive path and never extracted to the filesystem.
pub struct ZipArchive<'a> {
    bytes: &'a [u8],
    files: BTreeMap<String, Member>,
}

/// A dotLottie 1 or 2 archive.
pub struct DotLottie<'a> {
    archive: ZipArchive<'a>,
    animations: Vec<String>,
    version: u8,
}

#[derive(Clone, Copy)]
struct Member {
    start: usize,
    size: usize,
    expanded: usize,
    method: u16,
    crc: u32,
}

impl<'a> ZipArchive<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_ARCHIVE {
            return Err(Error::Limit);
        }
        let first = bytes.len().saturating_sub(65_557);
        let last = bytes.len().checked_sub(22).ok_or(Error::Format)?;
        let end = (first..=last)
            .rev()
            .find(|&at| {
                bytes.get(at..at + 4) == Some(b"PK\x05\x06")
                    && short(bytes, at + 20).is_ok_and(|len| at + 22 + len as usize == bytes.len())
            })
            .ok_or(Error::Format)?;
        let count = short(bytes, end + 10)?;
        if short(bytes, end + 4)? != 0
            || short(bytes, end + 6)? != 0
            || short(bytes, end + 8)? != count
            || count > 512
        {
            return Err(Error::Format);
        }
        let directory = word(bytes, end + 16)? as usize;
        let size = word(bytes, end + 12)? as usize;
        if directory.checked_add(size) != Some(end) {
            return Err(Error::Format);
        }
        let mut files = BTreeMap::new();
        let mut at = directory;
        for _ in 0..count {
            let header = bytes.get(at..at + 46).ok_or(Error::Format)?;
            if &header[..4] != b"PK\x01\x02"
                || short(header, 34)? != 0
                || short(header, 8)? & 1 != 0
            {
                return Err(Error::Format);
            }
            let name_len = short(header, 28)? as usize;
            let name = bytes
                .get(at + 46..at + 46 + name_len)
                .ok_or(Error::Format)?;
            at += 46 + name_len + short(header, 30)? as usize + short(header, 32)? as usize;
            if at > end {
                return Err(Error::Format);
            }
            let name = core::str::from_utf8(name).map_err(|_| Error::Format)?;
            if name.ends_with('/') && word(header, 24)? == 0 {
                continue;
            }
            if !relative(name) {
                return Err(Error::Format);
            }
            let offset = word(header, 42)? as usize;
            let member_bytes = bytes.get(offset..directory).ok_or(Error::Format)?;
            let local = member_bytes.get(..30).ok_or(Error::Format)?;
            let method = short(header, 10)?;
            let local_len = short(local, 26)? as usize;
            if &local[..4] != b"PK\x03\x04"
                || short(local, 8)? != method
                || short(local, 6)? & 1 != 0
                || member_bytes.get(30..30 + local_len) != Some(name.as_bytes())
            {
                return Err(Error::Format);
            }
            let start = offset + 30 + local_len + short(local, 28)? as usize;
            let size = word(header, 20)? as usize;
            let expanded = word(header, 24)? as usize;
            if !matches!(method, 0 | 8)
                || expanded > MAX_MEMBER
                || start.checked_add(size).is_none_or(|end| end > directory)
                || (method == 0 && size != expanded)
            {
                return Err(Error::Limit);
            }
            if files
                .insert(
                    name.to_string(),
                    Member {
                        start,
                        size,
                        expanded,
                        method,
                        crc: word(header, 16)?,
                    },
                )
                .is_some()
            {
                return Err(Error::Format);
            }
        }
        if at != end {
            return Err(Error::Format);
        }
        Ok(Self { bytes, files })
    }

    pub fn contains(&self, name: &str) -> bool {
        self.files.contains_key(name)
    }

    pub fn read(&self, name: &str) -> Result<Vec<u8>, Error> {
        let entry = self.files.get(name).ok_or(Error::Format)?;
        let bytes = &self.bytes[entry.start..entry.start + entry.size];
        let value = if entry.method == 8 {
            gzip::deflate(bytes, entry.expanded, MAX_MEMBER)?
        } else {
            bytes.to_vec()
        };
        if gzip::crc32(&value) != entry.crc {
            return Err(Error::Format);
        }
        Ok(value)
    }
}

impl<'a> DotLottie<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        let mut archive = Self {
            archive: ZipArchive::parse(bytes)?,
            animations: Vec::new(),
            version: 1,
        };
        let manifest = archive.resource("manifest.json")?;
        let manifest = json::parse(core::str::from_utf8(&manifest).map_err(|_| Error::Format)?)?;
        archive.version = match manifest.field("version").text() {
            Some("1" | "1.0") => 1,
            Some("2" | "2.0") => 2,
            _ => return Err(Error::Format),
        };
        let entries = manifest.field("animations").array();
        if entries.is_empty() || entries.len() > 128 {
            return Err(Error::Format);
        }
        for item in entries {
            let id = item
                .field("id")
                .text()
                .filter(|id| relative(id) && !id.contains('/'))
                .ok_or(Error::Format)?;
            if archive.animations.iter().any(|name| name == id)
                || !archive.archive.contains(&archive.animation_path(id))
            {
                return Err(Error::Format);
            }
            archive.animations.push(id.to_string());
        }
        Ok(archive)
    }

    pub const fn version(&self) -> u8 {
        self.version
    }

    pub fn animations(&self) -> &[String] {
        &self.animations
    }

    pub fn animation(&self, id: &str) -> Result<Lottie, Error> {
        self.load_animation(id, &Json::Empty)
    }

    /// Apply a named dotLottie 2 theme before extracting its animation and images.
    pub fn animation_with_theme(&self, id: &str, theme: &str) -> Result<Lottie, Error> {
        if self.version != 2 || !relative(theme) || theme.contains('/') {
            return Err(Error::Format);
        }
        let bytes = self.resource(&alloc::format!("t/{theme}.json"))?;
        let rules = json::parse(core::str::from_utf8(&bytes).map_err(|_| Error::Format)?)?;
        self.load_animation(id, &theme::overrides(&rules, id)?)
    }

    fn load_animation(&self, id: &str, overrides: &Json) -> Result<Lottie, Error> {
        if !self.animations.iter().any(|name| name == id) {
            return Err(Error::Format);
        }
        let bytes = self.resource(&self.animation_path(id))?;
        if bytes.len() > super::lottie::MAX_JSON {
            return Err(Error::Limit);
        }
        let document = json::parse(core::str::from_utf8(&bytes).map_err(|_| Error::Format)?)?;
        Lottie::from_document(document, overrides, &mut |name| {
            self.resource(name).ok().or_else(|| {
                let folder = if self.version == 2 { "i" } else { "images" };
                self.resource(&alloc::format!("{folder}/{name}")).ok()
            })
        })
    }

    /// Access images, fonts, themes and state machine definitions by archive path.
    pub fn resource(&self, name: &str) -> Result<Vec<u8>, Error> {
        self.archive.read(name)
    }

    fn animation_path(&self, id: &str) -> String {
        let dir = if self.version == 2 { "a" } else { "animations" };
        alloc::format!("{dir}/{id}.json")
    }
}

pub(super) fn relative(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 240
        && !value.contains(['\\', ':'])
        && !value.chars().any(char::is_control)
        && value
            .split('/')
            .all(|part| !matches!(part, "" | "." | ".."))
}

fn short(bytes: &[u8], offset: usize) -> Result<u16, Error> {
    let field = bytes.get(offset..offset + 2).ok_or(Error::Format)?;
    Ok(u16::from_le_bytes(field.try_into().unwrap()))
}

fn word(bytes: &[u8], offset: usize) -> Result<u32, Error> {
    let field = bytes.get(offset..offset + 4).ok_or(Error::Format)?;
    Ok(u32::from_le_bytes(field.try_into().unwrap()))
}
