use ffcrate_transfer::{
    BackgroundCommand as Command, BackgroundDownload, BackgroundStatus as Status,
    BackgroundTransport,
};
use std::io;

pub(super) struct SystemDownloads;

impl BackgroundTransport for SystemDownloads {
    fn apply(&self, download: &BackgroundDownload<'_>, command: Command) -> io::Result<Status> {
        #[cfg(windows)]
        {
            super::native::background_transfer(download, command)
        }
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
        {
            let verb = match command {
                Command::Ensure => "ensure",
                Command::Pause => "pause",
                Command::Cancel => "cancel",
            };
            let fields = call(verb, download)?;
            match fields.as_slice() {
                [kind, path] if kind == "file" => Ok(Status::Downloaded(path.into())),
                [kind, message] if kind == "failed" => Ok(Status::Failed(message.clone())),
                [kind, received, total] if kind == "pending" => {
                    let received = received.parse().map_err(io::Error::other)?;
                    Ok(Status::Pending {
                        received,
                        total: total.parse().ok(),
                    })
                }
                _ => Err(io::Error::other("Invalid background transfer result")),
            }
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn call(verb: &str, download: &BackgroundDownload<'_>) -> io::Result<Vec<String>> {
    use ffcrate_system::{Reply, Status, wire};
    use std::ffi::c_void;
    unsafe extern "C" {
        fn ff_apple_background_transfer(
            packet: *const u8,
            len: usize,
            target: *mut c_void,
            receive: extern "C" fn(*mut c_void, *const u8, usize),
        ) -> bool;
    }
    extern "C" fn receive(target: *mut c_void, bytes: *const u8, len: usize) {
        if len != 0 && !bytes.is_null() && len <= ffcrate_system::MAX_PACKET_BYTES {
            unsafe { &mut *target.cast::<Vec<u8>>() }
                .extend_from_slice(unsafe { std::slice::from_raw_parts(bytes, len) });
        }
    }
    let packet = wire::packet(
        verb,
        &[
            download.token.clone(),
            download.source.into(),
            download.limit.to_string(),
        ],
    );
    let mut buffer = Vec::<u8>::new();
    if !unsafe {
        ff_apple_background_transfer(
            packet.as_ptr(),
            packet.len(),
            (&mut buffer as *mut Vec<u8>).cast(),
            receive,
        )
    } {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Background URLSession did not answer",
        ));
    }
    let reply = std::str::from_utf8(&buffer)
        .ok()
        .and_then(Reply::decode)
        .ok_or_else(|| io::Error::other("Invalid URLSession reply"))?;
    if reply.status != Status::Ready {
        return Err(io::Error::other(
            reply.message().unwrap_or("Background URLSession failed"),
        ));
    }
    Ok(reply.fields().to_vec())
}

#[cfg(target_os = "android")]
fn call(verb: &str, download: &BackgroundDownload<'_>) -> io::Result<Vec<String>> {
    let mut request = Vec::new();
    for field in [verb, &download.token, download.source] {
        request.extend_from_slice(&(field.len() as u32).to_be_bytes());
        request.extend_from_slice(field.as_bytes());
    }
    request.extend_from_slice(&download.limit.to_be_bytes());
    let answer = super::native::android_service(11, &request).map_err(io::Error::other)?;
    let Some((status, mut data)) = answer.split_first() else {
        return Err(io::Error::other("Missing DownloadManager reply"));
    };
    if *status != 0 {
        return Err(io::Error::other(String::from_utf8_lossy(data).into_owned()));
    }
    fn field(data: &mut &[u8]) -> Option<String> {
        let (size, body) = data.split_at_checked(4)?;
        let size = u32::from_be_bytes(size.try_into().ok()?) as usize;
        let (field, rest) = body.split_at_checked(size)?;
        *data = rest;
        String::from_utf8(field.to_vec()).ok()
    }
    let mut result = Vec::new();
    while !data.is_empty() && result.len() < 3 {
        result.push(
            field(&mut data).ok_or_else(|| io::Error::other("Invalid DownloadManager reply"))?,
        );
    }
    if !data.is_empty() {
        return Err(io::Error::other("Oversized DownloadManager reply"));
    }
    Ok(result)
}
