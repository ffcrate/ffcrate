//! Bounded HTTPS downloads through the operating system transport.
use std::path::Path;

#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "apple.rs"]
mod native;

#[cfg(windows)]
#[path = "windows.rs"]
mod native;

#[cfg(windows)]
#[doc(hidden)]
pub use native::WindowsWebSocket;

#[cfg(target_os = "android")]
mod native {
    use super::{Path, Range, Response};
    use ffcrate_android_bridge as bridge;

    pub(super) fn download(url: &str, path: &Path, limit: u64, quick: bool) -> Result<(), String> {
        let mut request = Vec::new();
        bridge::string(&mut request, url);
        bridge::string(
            &mut request,
            path.to_str().ok_or("invalid destination path")?,
        );
        request.extend_from_slice(&limit.to_be_bytes());
        request.push(u8::from(quick));
        bridge::call(1, &request).map(|_| ())
    }

    pub(super) fn tus(
        url: &str,
        segment: Option<(u64, &[u8])>,
    ) -> Result<super::UploadCheckpoint, String> {
        let mut request = Vec::new();
        bridge::string(&mut request, url);
        let (offset, bytes) = segment.map_or((-1, &[][..]), |(offset, bytes)| {
            (i64::try_from(offset).unwrap_or(-1), bytes)
        });
        request.extend_from_slice(&offset.to_be_bytes());
        bridge::bytes(&mut request, bytes);
        let result = bridge::call(12, &request)?;
        let mut reader = bridge::Reader::new(&result);
        let status = u16::from_be_bytes(reader.take(2)?.try_into().unwrap());
        let offset = u64::try_from(reader.i64()?).ok();
        let length = u64::try_from(reader.i64()?).ok();
        Ok(super::UploadCheckpoint {
            status,
            offset,
            length,
        })
    }

    pub(super) fn fetch_range(
        url: &str,
        path: &Path,
        range: Range<'_>,
    ) -> Result<Response, String> {
        let mut request = Vec::new();
        bridge::string(&mut request, url);
        bridge::string(
            &mut request,
            path.to_str().ok_or("invalid destination path")?,
        );
        request.extend_from_slice(&range.limit.to_be_bytes());
        bridge::string(&mut request, &range.header());
        bridge::string(&mut request, range.validator.unwrap_or_default());
        let packet = bridge::call(10, &request).map_err(|error| error.to_string())?;
        let mut reader = bridge::Reader::new(&packet);
        let decode = || "invalid Android range response".to_owned();
        let status = reader
            .string()
            .map_err(|_| decode())?
            .parse()
            .map_err(|_| decode())?;
        let content_range = reader.string().map_err(|_| decode())?.to_owned();
        let etag = reader.string().map_err(|_| decode())?.to_owned();
        Ok(Response {
            status,
            content_range,
            etag,
        })
    }
}

#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android", windows)))]
mod native {
    use super::{Path, Range, Response};

    pub(super) fn download(_: &str, _: &Path, _: u64, _: bool) -> Result<(), String> {
        Err("no built-in HTTPS transport on this platform".into())
    }

    pub(super) fn fetch_range(_: &str, _: &Path, _: Range<'_>) -> Result<Response, String> {
        Err("no built-in HTTPS transport on this platform".into())
    }
}

/// Download to a caller-created temporary file. The caller publishes it after success.
pub fn download(url: &str, destination: &Path, limit: u64, quick: bool) -> Result<(), String> {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("expected a valid HTTPS URL".into());
    }
    native::download(url, destination, limit, quick)
}

/// One inclusive HTTP byte range and a bound on the staged response body.
#[derive(Clone, Copy, Debug)]
pub struct Range<'a> {
    pub start: u64,
    pub end: u64,
    pub limit: u64,
    pub validator: Option<&'a str>,
}

impl Range<'_> {
    fn header(self) -> String {
        format!("bytes={}-{}", self.start, self.end)
    }
}

/// Metadata describes the bytes actually staged. Check it before appending.
#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    pub content_range: String,
    pub etag: String,
}

/// A checked server checkpoint from a tus 1.0 upload resource.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UploadCheckpoint {
    pub status: u16,
    pub offset: Option<u64>,
    pub length: Option<u64>,
}

/// Inspect the server offset or append one bounded upload segment over HTTPS.
pub fn tus(url: &str, segment: Option<(u64, &[u8])>) -> Result<UploadCheckpoint, String> {
    let authority = url
        .strip_prefix("https://")
        .and_then(|url| url.split(['/', '?']).next());
    if authority.is_none_or(|host| host.is_empty() || host.contains(['@', '%']))
        || url.len() > 4096
        || url.contains(['#', '\\'])
        || url.chars().any(|ch| ch.is_control() || ch.is_whitespace())
        || segment.is_some_and(|(offset, bytes)| {
            bytes.is_empty()
                || bytes.len() > 8 * 1024 * 1024
                || offset.checked_add(bytes.len() as u64).is_none()
        })
    {
        return Err("invalid tus request".into());
    }
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android", windows))]
    {
        native::tus(url, segment)
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android", windows)))]
    {
        Err("tus HTTPS is unavailable on this system transport".into())
    }
}

pub fn fetch_range(url: &str, destination: &Path, range: Range<'_>) -> Result<Response, String> {
    let authority = url
        .strip_prefix("https://")
        .and_then(|url| url.split(['/', '?']).next());
    if authority.is_none_or(|host| host.is_empty() || host.contains(['@', '%']))
        || url.len() > 4096
        || url.contains(['#', '\\'])
        || url.chars().any(|ch| ch.is_control() || ch.is_whitespace())
        || range.start > range.end
        || range.limit == 0
        || range
            .validator
            .is_some_and(|tag| tag.len() > 512 || tag.chars().any(char::is_control))
    {
        return Err("invalid HTTPS byte range request".into());
    }
    native::fetch_range(url, destination, range)
}

/// Bounded WinHTTP probe for device services. Returns any received HTTP status.
#[cfg(windows)]
pub fn probe(
    url: &str,
    timeout: std::time::Duration,
    graphql: bool,
) -> Result<(u16, Vec<u8>), String> {
    if url.contains(['#', '\\']) || url.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err("expected an HTTPS endpoint".into());
    }
    native::probe(url, timeout, graphql)
}
