use super::{Range, Response, UploadCheckpoint};
use std::{os::unix::ffi::OsStrExt, path::Path};

unsafe extern "C" {
    fn ff_http_get(
        url: *const u8,
        url_len: usize,
        path: *const u8,
        path_len: usize,
        limit: u64,
        quick: bool,
        error: *mut u8,
        error_len: usize,
    ) -> bool;
    fn ff_http_range(
        url: *const u8,
        url_len: usize,
        path: *const u8,
        path_len: usize,
        range: *const u8,
        range_len: usize,
        tag: *const u8,
        tag_len: usize,
        limit: u64,
        content_range: *mut u8,
        etag: *mut u8,
        error: *mut u8,
    ) -> u16;
    fn ff_http_tus(
        url: *const u8,
        url_len: usize,
        patch: bool,
        at: u64,
        body: *const u8,
        body_len: usize,
        version: *mut u8,
        offset: *mut u8,
        length: *mut u8,
        error: *mut u8,
    ) -> u16;
}

pub(super) fn tus(url: &str, segment: Option<(u64, &[u8])>) -> Result<UploadCheckpoint, String> {
    let (at, body) = segment.unwrap_or((0, &[]));
    let (mut version, mut offset, mut length, mut error) = ([0; 513], [0; 513], [0; 513], [0; 513]);
    let status = unsafe {
        ff_http_tus(
            url.as_ptr(),
            url.len(),
            segment.is_some(),
            at,
            body.as_ptr(),
            body.len(),
            version.as_mut_ptr(),
            offset.as_mut_ptr(),
            length.as_mut_ptr(),
            error.as_mut_ptr(),
        )
    };
    fn read(value: &[u8]) -> &str {
        std::str::from_utf8(value.split(|byte| *byte == 0).next().unwrap_or_default())
            .unwrap_or_default()
    }
    if status == 0 {
        return Err(read(&error).to_owned());
    }
    if matches!(status, 200 | 204) && read(&version) != "1.0.0" {
        return Err("wrong tus protocol version".into());
    }
    Ok(UploadCheckpoint {
        status,
        offset: read(&offset).parse().ok(),
        length: read(&length).parse().ok(),
    })
}

pub(super) fn fetch_range(url: &str, path: &Path, range: Range<'_>) -> Result<Response, String> {
    fn read(value: &[u8; 513]) -> String {
        String::from_utf8_lossy(&value[..value.iter().position(|&b| b == 0).unwrap_or(value.len())])
            .into_owned()
    }
    let path = path.as_os_str().as_bytes();
    let header = range.header();
    let tag = range.validator.unwrap_or_default();
    let (mut content_range, mut etag, mut error) = ([0; 513], [0; 513], [0; 513]);
    let status = unsafe {
        ff_http_range(
            url.as_ptr(),
            url.len(),
            path.as_ptr(),
            path.len(),
            header.as_ptr(),
            header.len(),
            tag.as_ptr(),
            tag.len(),
            range.limit,
            content_range.as_mut_ptr(),
            etag.as_mut_ptr(),
            error.as_mut_ptr(),
        )
    };
    if status == 0 {
        return Err(read(&error));
    }
    Ok(Response {
        status,
        content_range: read(&content_range),
        etag: read(&etag),
    })
}

pub(super) fn download(
    url: &str,
    destination: &Path,
    limit: u64,
    quick: bool,
) -> Result<(), String> {
    let path = destination.as_os_str().as_bytes();
    let mut error = [0; 512];
    let ok = unsafe {
        ff_http_get(
            url.as_ptr(),
            url.len(),
            path.as_ptr(),
            path.len(),
            limit,
            quick,
            error.as_mut_ptr(),
            error.len(),
        )
    };
    if !ok {
        let end = error.iter().position(|b| *b == 0).unwrap_or(error.len());
        return Err(String::from_utf8_lossy(&error[..end]).into_owned());
    }
    Ok(())
}
