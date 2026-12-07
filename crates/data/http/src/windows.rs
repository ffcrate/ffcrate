use super::{Range, Response};
use std::{
    ffi::c_void,
    fs::OpenOptions,
    io::Write,
    path::Path,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};

type Handle = *mut c_void;

#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpCloseHandle(handle: Handle) -> i32;
    fn WinHttpSetTimeouts(
        handle: Handle,
        resolve: i32,
        connect: i32,
        send: i32,
        receive: i32,
    ) -> i32;
    fn WinHttpSetOption(handle: Handle, option: u32, data: *const c_void, length: u32) -> i32;
    fn WinHttpConnect(session: Handle, host: *const u16, port: u16, reserved: u32) -> Handle;
    fn WinHttpOpenRequest(
        connection: Handle,
        verb: *const u16,
        object: *const u16,
        version: *const u16,
        referer: *const u16,
        types: *const *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpSendRequest(
        request: Handle,
        headers: *const u16,
        headers_len: u32,
        body: *const c_void,
        body_len: u32,
        total: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: Handle, reserved: *const c_void) -> i32;
    fn WinHttpQueryHeaders(
        request: Handle,
        level: u32,
        name: *const u16,
        buffer: *mut c_void,
        size: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpReadData(request: Handle, buffer: *mut c_void, count: u32, received: *mut u32)
    -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

struct Http(Handle);
impl Http {
    fn wrap(handle: Handle) -> Result<Self, String> {
        if handle.is_null() {
            Err(std::io::Error::last_os_error().to_string())
        } else {
            Ok(Self(handle))
        }
    }
}
impl Drop for Http {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn windows_ok(status: i32) -> Result<(), String> {
    (status != 0)
        .then_some(())
        .ok_or_else(|| std::io::Error::last_os_error().to_string())
}

pub(super) fn download(url: &str, path: &Path, limit: u64, quick: bool) -> Result<(), String> {
    receive(url, path, limit, quick, None).map(|_| ())
}

pub(super) fn fetch_range(url: &str, path: &Path, range: Range<'_>) -> Result<Response, String> {
    receive(url, path, range.limit, false, Some(range))
}

fn receive(
    url: &str,
    path: &Path,
    limit: u64,
    quick: bool,
    range: Option<Range<'_>>,
) -> Result<Response, String> {
    let rest = url.strip_prefix("https://").ok_or("expected HTTPS")?;
    let split = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, resource) = rest.split_at(split);
    let (host, port) = https_authority(authority)?;
    let resource = if resource.starts_with('/') {
        resource.to_string()
    } else {
        format!("/{resource}")
    };
    let mut output = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    let timeout = if quick { 6_000 } else { 30_000 };
    let allowed = Duration::from_secs(if quick { 10 } else { 600 });
    let start = Instant::now();
    unsafe {
        let session = Http::wrap(WinHttpOpen(
            wide("FFCrate/1").as_ptr(),
            4,
            null(),
            null(),
            0,
        ))?;
        windows_ok(WinHttpSetTimeouts(
            session.0, timeout, timeout, timeout, timeout,
        ))?;
        let connection = Http::wrap(WinHttpConnect(session.0, wide(host).as_ptr(), port, 0))?;
        let request = Http::wrap(WinHttpOpenRequest(
            connection.0,
            null(),
            wide(&resource).as_ptr(),
            null(),
            null(),
            null(),
            0x0080_0000,
        ))?;
        let https_only = 1_u32;
        windows_ok(WinHttpSetOption(
            request.0,
            88,
            (&raw const https_only).cast(),
            4,
        ))?;
        // Cookies and automatic credential forwarding are unnecessary for public/update feeds.
        let disable = 0x0000_0005_u32;
        windows_ok(WinHttpSetOption(
            request.0,
            63,
            (&raw const disable).cast(),
            4,
        ))?;
        let headers = range.map_or_else(Vec::new, |range| {
            let mut headers = format!("Accept-Encoding: identity\r\nRange: {}\r\n", range.header());
            if let Some(tag) = range.validator {
                headers.push_str(&format!("If-Range: {tag}\r\n"));
            }
            wide(&headers)
        });
        let (header, length) = if headers.is_empty() {
            (null(), 0)
        } else {
            (headers.as_ptr(), u32::MAX)
        };
        windows_ok(WinHttpSendRequest(
            request.0,
            header,
            length,
            null(),
            0,
            0,
            0,
        ))?;
        windows_ok(WinHttpReceiveResponse(request.0, null()))?;
        let mut status = 0_u32;
        let mut size = 4;
        windows_ok(WinHttpQueryHeaders(
            request.0,
            19 | 0x2000_0000,
            null(),
            (&raw mut status).cast(),
            &mut size,
            null_mut(),
        ))?;
        if status != 200 && !(range.is_some() && status == 206) {
            return Err(format!("HTTP {status}"));
        }
        let response = Response {
            status: status as u16,
            content_range: header_value(request.0, "Content-Range"),
            etag: header_value(request.0, "ETag"),
        };
        let mut bytes = [0_u8; 32768];
        let mut total = 0;
        loop {
            if start.elapsed() > allowed {
                return Err("download exceeded its deadline".into());
            }
            let mut size = 0;
            windows_ok(WinHttpReadData(
                request.0,
                bytes.as_mut_ptr().cast(),
                bytes.len() as u32,
                &mut size,
            ))?;
            if size == 0 {
                break;
            }
            total += u64::from(size);
            if total > limit {
                return Err("response exceeds the size limit".into());
            }
            output
                .write_all(&bytes[..size as usize])
                .map_err(|error| error.to_string())?;
        }
        Ok(response)
    }
}

fn header_value(request: Handle, name: &str) -> String {
    let mut buffer = [0_u16; 513];
    let mut bytes = std::mem::size_of_val(&buffer) as u32;
    let success = unsafe {
        WinHttpQueryHeaders(
            request,
            65535,
            wide(name).as_ptr(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
            null_mut(),
        )
    };
    if success == 0 {
        return String::new();
    }
    let length = buffer
        .iter()
        .position(|&value| value == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
}
fn https_authority(authority: &str) -> Result<(&str, u16), String> {
    let (host, port) = if let Some(address) = authority.strip_prefix('[') {
        let (host, suffix) = address.split_once(']').ok_or("invalid IPv6 host")?;
        match suffix.strip_prefix(':') {
            Some(port) => (host, port.parse().map_err(|_| "invalid HTTPS port")?),
            None if suffix.is_empty() => (host, 443),
            _ => return Err("invalid HTTPS authority".into()),
        }
    } else if let Some((host, port)) = authority.split_once(':') {
        (host, port.parse().map_err(|_| "invalid HTTPS port")?)
    } else {
        (authority, 443)
    };
    if host.is_empty() || port == 0 || host.contains('@') {
        return Err("invalid HTTPS authority".into());
    }
    Ok((host, port))
}

pub(super) fn probe(url: &str, allowed: Duration, graphql: bool) -> Result<(u16, Vec<u8>), String> {
    let rest = url.strip_prefix("https://").ok_or("expected HTTPS")?;
    let split = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, resource) = rest.split_at(split);
    let (host, port) = https_authority(authority)?;
    let resource = if resource.starts_with('/') {
        resource.to_owned()
    } else {
        format!("/{resource}")
    };
    let timeout = allowed.as_millis().clamp(250, 30000) as i32;
    let start = Instant::now();
    unsafe {
        let session = Http::wrap(WinHttpOpen(
            wide("FFCrate/1").as_ptr(),
            4,
            null(),
            null(),
            0,
        ))?;
        windows_ok(WinHttpSetTimeouts(
            session.0, timeout, timeout, timeout, timeout,
        ))?;
        let connection = Http::wrap(WinHttpConnect(session.0, wide(host).as_ptr(), port, 0))?;
        let verb = wide(if graphql { "POST" } else { "HEAD" });
        let request = Http::wrap(WinHttpOpenRequest(
            connection.0,
            verb.as_ptr(),
            wide(&resource).as_ptr(),
            null(),
            null(),
            null(),
            0x0080_0000,
        ))?;
        // Disable cookies, automatic authentication and redirection for explicit probes.
        let disabled = 0x0000_0007_u32;
        windows_ok(WinHttpSetOption(
            request.0,
            63,
            (&raw const disabled).cast(),
            4,
        ))?;
        let headers = wide(
            "Content-Type: application/json\r\nAccept: application/graphql-response+json, application/json\r\n",
        );
        let query = br#"{"query":"query FFCrateConnectionProbe { __typename }"}"#;
        let (names, data, size) = if graphql {
            (headers.as_ptr(), query.as_ptr().cast(), query.len() as u32)
        } else {
            (null(), null(), 0)
        };
        windows_ok(WinHttpSendRequest(
            request.0,
            names,
            if graphql { u32::MAX } else { 0 },
            data,
            size,
            size,
            0,
        ))?;
        windows_ok(WinHttpReceiveResponse(request.0, null()))?;
        let mut status = 0_u32;
        let mut size = 4;
        windows_ok(WinHttpQueryHeaders(
            request.0,
            19 | 0x2000_0000,
            null(),
            (&raw mut status).cast(),
            &mut size,
            null_mut(),
        ))?;
        let mut body = Vec::new();
        if graphql && (200..300).contains(&status) {
            let mut chunk = [0_u8; 2048];
            loop {
                if start.elapsed() >= allowed {
                    body.clear();
                    break;
                }
                let mut count = 0;
                let read = WinHttpReadData(
                    request.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut count,
                );
                if read == 0 || count as usize + body.len() > 16384 {
                    body.clear();
                    break;
                }
                if count == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..count as usize]);
            }
        }
        Ok((status as u16, body))
    }
}

pub(super) fn tus(
    url: &str,
    segment: Option<(u64, &[u8])>,
) -> Result<super::UploadCheckpoint, String> {
    let rest = url.strip_prefix("https://").ok_or("expected HTTPS")?;
    let split = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, resource) = rest.split_at(split);
    let (host, port) = https_authority(authority)?;
    let resource = if resource.starts_with('/') {
        resource.to_owned()
    } else {
        format!("/{resource}")
    };
    let verb = wide(if segment.is_some() { "PATCH" } else { "HEAD" });
    let mut headers = String::from("Tus-Resumable: 1.0.0\r\n");
    let mut bytes = &[][..];
    if let Some((at, body)) = segment {
        headers.push_str(&format!(
            "Content-Type: application/offset+octet-stream\r\nUpload-Offset: {at}\r\n"
        ));
        bytes = body;
    }
    let headers = wide(&headers);
    unsafe {
        let session = Http::wrap(WinHttpOpen(
            wide("FFCrate/1").as_ptr(),
            4,
            null(),
            null(),
            0,
        ))?;
        windows_ok(WinHttpSetTimeouts(
            session.0, 20_000, 20_000, 20_000, 20_000,
        ))?;
        let connection = Http::wrap(WinHttpConnect(session.0, wide(host).as_ptr(), port, 0))?;
        let request = Http::wrap(WinHttpOpenRequest(
            connection.0,
            verb.as_ptr(),
            wide(&resource).as_ptr(),
            null(),
            null(),
            null(),
            0x0080_0000,
        ))?;
        let disabled = 0x0000_0007_u32;
        windows_ok(WinHttpSetOption(
            request.0,
            63,
            (&raw const disabled).cast(),
            4,
        ))?;
        windows_ok(WinHttpSendRequest(
            request.0,
            headers.as_ptr(),
            u32::MAX,
            if bytes.is_empty() {
                null()
            } else {
                bytes.as_ptr().cast()
            },
            bytes.len() as u32,
            bytes.len() as u32,
            0,
        ))?;
        windows_ok(WinHttpReceiveResponse(request.0, null()))?;
        let mut status = 0_u32;
        let mut size = 4;
        windows_ok(WinHttpQueryHeaders(
            request.0,
            19 | 0x2000_0000,
            null(),
            (&raw mut status).cast(),
            &mut size,
            null_mut(),
        ))?;
        if matches!(status, 200 | 204) && header_value(request.0, "Tus-Resumable") != "1.0.0" {
            return Err("wrong tus protocol version".into());
        }
        Ok(super::UploadCheckpoint {
            status: status as u16,
            offset: header_value(request.0, "Upload-Offset").parse().ok(),
            length: header_value(request.0, "Upload-Length").parse().ok(),
        })
    }
}

#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpWebSocketCompleteUpgrade(request: Handle, context: usize) -> Handle;
    fn WinHttpWebSocketReceive(
        socket: Handle,
        bytes: *mut c_void,
        len: u32,
        read: *mut u32,
        kind: *mut u32,
    ) -> u32;
    fn WinHttpWebSocketSend(socket: Handle, kind: u32, bytes: *const c_void, len: u32) -> u32;
    fn WinHttpWebSocketShutdown(socket: Handle, code: u16, bytes: *const c_void, len: u32) -> u32;
    fn WinHttpWebSocketQueryCloseStatus(
        socket: Handle,
        code: *mut u16,
        bytes: *mut c_void,
        len: u32,
        read: *mut u32,
    ) -> u32;
}

pub struct WindowsWebSocket {
    // WinHTTP supports one receiver and one sender on this handle. The owner
    // remains alive until both have stopped using it.
    socket: usize,
    connection: usize,
    session: usize,
}

impl WindowsWebSocket {
    pub fn open(url: &str) -> Result<Self, String> {
        let (scheme, rest) = url.split_once("://").ok_or("invalid WebSocket URL")?;
        if url.len() > 4096
            || url.contains(['#', '\\', '@'])
            || url.chars().any(|ch| ch.is_control() || ch.is_whitespace())
        {
            return Err("invalid WebSocket URL".into());
        }
        let split = rest.find(['/', '?']).unwrap_or(rest.len());
        let (authority, resource) = rest.split_at(split);
        let port_present = if let Some((_, tail)) = authority.split_once(']') {
            !tail.is_empty()
        } else {
            authority.contains(':')
        };
        let (host, mut port) = https_authority(authority)?;
        let secure = match scheme {
            "wss" => true,
            "ws" if matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]") => false,
            _ => return Err("WebSocket requires WSS or a loopback WS endpoint".into()),
        };
        if !secure && !port_present {
            port = 80;
        }
        let resource = if resource.starts_with('/') {
            resource.to_owned()
        } else {
            format!("/{resource}")
        };
        unsafe {
            let session = Http::wrap(WinHttpOpen(
                wide("FFCrate/1").as_ptr(),
                4,
                null(),
                null(),
                0,
            ))?;
            windows_ok(WinHttpSetTimeouts(
                session.0, 12_000, 12_000, 12_000, 30_000,
            ))?;
            let connection = Http::wrap(WinHttpConnect(session.0, wide(host).as_ptr(), port, 0))?;
            let request = Http::wrap(WinHttpOpenRequest(
                connection.0,
                wide("GET").as_ptr(),
                wide(&resource).as_ptr(),
                null(),
                null(),
                null(),
                if secure { 0x0080_0000 } else { 0 },
            ))?;
            let disable = 2u32 | 1u32;
            windows_ok(WinHttpSetOption(
                request.0,
                63,
                (&raw const disable).cast(),
                4,
            ))?;
            windows_ok(WinHttpSetOption(request.0, 114, null(), 0))?;
            windows_ok(WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0))?;
            windows_ok(WinHttpReceiveResponse(request.0, null()))?;
            let (mut code, mut size) = (0u32, 4u32);
            windows_ok(WinHttpQueryHeaders(
                request.0,
                19 | 0x2000_0000,
                null(),
                (&raw mut code).cast(),
                &mut size,
                null_mut(),
            ))?;
            if code != 101 {
                return Err(format!("WebSocket upgrade returned HTTP {code}"));
            }
            let socket = Http::wrap(WinHttpWebSocketCompleteUpgrade(request.0, 0))?;
            let handles = Self {
                socket: socket.0 as usize,
                connection: connection.0 as usize,
                session: session.0 as usize,
            };
            std::mem::forget(socket);
            std::mem::forget(connection);
            std::mem::forget(session);
            Ok(handles)
        }
    }

    pub fn receive(&self, bytes: &mut [u8]) -> std::io::Result<(usize, u32)> {
        let (mut size, mut kind) = (0, 0);
        let result = unsafe {
            WinHttpWebSocketReceive(
                self.socket as Handle,
                bytes.as_mut_ptr().cast(),
                bytes.len() as u32,
                &mut size,
                &mut kind,
            )
        };
        if result == 0 {
            Ok((size as usize, kind))
        } else {
            Err(std::io::Error::from_raw_os_error(result as i32))
        }
    }

    pub fn send(&self, text: bool, bytes: &[u8]) -> std::io::Result<()> {
        let result = unsafe {
            WinHttpWebSocketSend(
                self.socket as Handle,
                if text { 2 } else { 0 },
                bytes.as_ptr().cast(),
                bytes.len() as u32,
            )
        };
        if result == 0 {
            Ok(())
        } else {
            Err(std::io::Error::from_raw_os_error(result as i32))
        }
    }

    pub fn shutdown(&self, code: u16) {
        unsafe {
            WinHttpWebSocketShutdown(self.socket as Handle, code, null(), 0);
        }
    }

    pub fn close_status(&self) -> (u16, String) {
        let mut reason = [0; 123];
        let (mut code, mut read) = (1006u16, 0);
        let result = unsafe {
            WinHttpWebSocketQueryCloseStatus(
                self.socket as Handle,
                &mut code,
                reason.as_mut_ptr().cast(),
                123,
                &mut read,
            )
        };
        if result == 0 && read <= 123 {
            (
                code,
                String::from_utf8_lossy(&reason[..read as usize]).into_owned(),
            )
        } else {
            (1006, String::new())
        }
    }
}

impl Drop for WindowsWebSocket {
    fn drop(&mut self) {
        for handle in [self.socket, self.connection, self.session] {
            drop(Http(handle as Handle));
        }
    }
}
