//! Immutable binary data with shared, zero-copy slices and bounded I/O.
use std::{
    io::{self, Read, Write},
    ops::RangeBounds,
    sync::Arc,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Mime(String);

impl Mime {
    pub fn new(value: &str) -> Option<Self> {
        let token = |text: &str| {
            !text.is_empty()
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"!#$&^_.+-".contains(&byte))
        };
        let (kind, subtype) = value.split_once('/')?;
        (value.len() <= 255 && token(kind) && token(subtype))
            .then(|| Self(value.to_ascii_lowercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone)]
pub struct Blob {
    backing: Arc<[u8]>,
    start: usize,
    end: usize,
    mime: Option<Mime>,
}

impl std::fmt::Debug for Blob {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Blob")
            .field("len", &self.len())
            .field("mime", &self.mime)
            .finish()
    }
}

impl Blob {
    pub fn new(bytes: impl Into<Arc<[u8]>>, mime: Option<Mime>) -> Self {
        let backing = bytes.into();
        let end = backing.len();
        Self {
            backing,
            start: 0,
            end,
            mime,
        }
    }

    pub fn read(reader: impl Read, limit: usize, mime: Option<Mime>) -> io::Result<Self> {
        let mut bytes = Vec::new();
        reader
            .take((limit as u64).saturating_add(1))
            .read_to_end(&mut bytes)?;
        if bytes.len() > limit {
            return Err(io::Error::other("blob exceeds its byte limit"));
        }
        Ok(Self::new(bytes, mime))
    }

    pub fn concat(parts: &[Self], limit: usize, mime: Option<Mime>) -> io::Result<Self> {
        let total = parts
            .iter()
            .try_fold(0_usize, |sum, part| sum.checked_add(part.len()))
            .filter(|&total| total <= limit)
            .ok_or_else(|| io::Error::other("blob exceeds its byte limit"))?;
        let mut bytes = Vec::with_capacity(total);
        for part in parts {
            bytes.extend_from_slice(part.as_bytes());
        }
        Ok(Self::new(bytes, mime))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.backing[self.start..self.end]
    }
    pub fn len(&self) -> usize {
        self.end - self.start
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn mime(&self) -> Option<&Mime> {
        self.mime.as_ref()
    }
    pub fn text(&self) -> Result<&str, std::str::Utf8Error> {
        std::str::from_utf8(self.as_bytes())
    }
    pub fn write(&self, mut writer: impl Write) -> io::Result<()> {
        writer.write_all(self.as_bytes())
    }

    pub fn slice(&self, range: impl RangeBounds<usize>) -> Option<Self> {
        use std::ops::Bound::*;
        let start = match range.start_bound() {
            Included(&n) => n,
            Excluded(&n) => n.checked_add(1)?,
            Unbounded => 0,
        };
        let end = match range.end_bound() {
            Included(&n) => n.checked_add(1)?,
            Excluded(&n) => n,
            Unbounded => self.len(),
        };
        (start <= end && end <= self.len()).then(|| Self {
            backing: Arc::clone(&self.backing),
            start: self.start + start,
            end: self.start + end,
            mime: self.mime.clone(),
        })
    }
}

impl AsRef<[u8]> for Blob {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

/// Transfer browser-owned data in bounded chunks through the system adapter.
pub struct BrowserBlob;

impl BrowserBlob {
    pub const MAX_CHUNK: usize = 48 * 1024;

    pub fn read(
        action: u64,
        locator: &str,
        offset: usize,
        length: usize,
    ) -> Option<ffcrate_system::Request> {
        if !locator.starts_with("blob:")
            || locator.len() > 8192
            || locator.chars().any(char::is_control)
            || length > Self::MAX_CHUNK
        {
            return None;
        }
        Some(ffcrate_system::Request::new(
            action,
            ffcrate_system::Operation::BrowserBlob,
            vec![
                "read".into(),
                locator.into(),
                offset.to_string(),
                length.to_string(),
            ],
        ))
    }

    pub fn publish(action: u64, blob: &Blob) -> Option<ffcrate_system::Request> {
        if blob.len() > Self::MAX_CHUNK {
            return None;
        }
        Some(ffcrate_system::Request::new(
            action,
            ffcrate_system::Operation::BrowserBlob,
            vec![
                "publish".into(),
                blob.mime().map_or("", Mime::as_str).into(),
                ffcrate_system::wire::hex(blob.as_bytes()),
            ],
        ))
    }

    /// Return the original blob size and the returned slice.
    pub fn chunk(reply: &ffcrate_system::Reply) -> Option<(usize, Blob)> {
        if reply.status != ffcrate_system::Status::Ready {
            return None;
        }
        let [total, mime, bytes] = reply.fields() else {
            return None;
        };
        let total = total.parse::<usize>().ok()?;
        if bytes.len() > Self::MAX_CHUNK * 2 {
            return None;
        }
        let bytes = ffcrate_system::wire::unhex(bytes)?;
        (bytes.len() <= total).then(|| (total, Blob::new(bytes, Mime::new(mime))))
    }

    pub fn url(reply: &ffcrate_system::Reply) -> Option<&str> {
        let [locator, _] = reply.fields() else {
            return None;
        };
        (reply.status == ffcrate_system::Status::Ready && locator.starts_with("blob:"))
            .then_some(locator)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_streams_and_nested_slices() {
        assert!(Blob::read(&b"abc"[..], 2, None).is_err());
        let blob = Blob::read(&b"abc"[..], 3, Mime::new("Text/Plain")).unwrap();
        assert_eq!(
            blob.slice(1..)
                .unwrap()
                .slice(..=0)
                .unwrap()
                .text()
                .unwrap(),
            "b"
        );
        assert_eq!(blob.mime().unwrap().as_str(), "text/plain");
        assert!(blob.slice(..=usize::MAX).is_none());
    }
}
