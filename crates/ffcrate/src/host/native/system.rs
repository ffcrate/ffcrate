use std::{collections::VecDeque, fmt::Write, sync::Mutex};

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
use crate::system::MAX_PACKET_BYTES;
use crate::system::{Operation, Reply, Request, Status};
#[cfg(windows)]
#[path = "windows_platform.rs"]
mod platform_windows;
#[cfg(target_os = "windows")]
pub(super) use platform_windows::lifecycle_changed as windows_lifecycle;

#[cfg(all(
    feature = "db",
    any(
        windows,
        target_vendor = "apple",
        target_os = "linux",
        target_os = "android"
    )
))]
#[path = "records.rs"]
mod records;

#[cfg(all(windows, feature = "network"))]
#[path = "windows_websocket.rs"]
mod sockets;

#[cfg(all(
    feature = "transfer",
    any(target_vendor = "apple", target_os = "android", windows)
))]
#[path = "background_upload.rs"]
mod background_upload;

type Completion = (u64, u64, Reply);
static COMPLETIONS: Mutex<VecDeque<Completion>> = Mutex::new(VecDeque::new());

pub(super) fn poll() -> Vec<Completion> {
    COMPLETIONS
        .lock()
        .map(|mut queue| queue.drain(..).collect())
        .unwrap_or_default()
}

pub(super) fn finish(window: u64, callback: u64, result: Reply) {
    if let Ok(mut queue) = COMPLETIONS.lock() {
        if queue.len() == 512 {
            queue.pop_front();
        }
        queue.push_back((window, callback, result));
    }
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn ffcrate_system_complete(
    window: u64,
    callback: u64,
    packet: *const u8,
    len: usize,
) {
    if packet.is_null() || len > MAX_PACKET_BYTES {
        return;
    }
    let bytes = unsafe { std::slice::from_raw_parts(packet, len) };
    if let Some(reply) = std::str::from_utf8(bytes).ok().and_then(Reply::decode) {
        finish(window, callback, reply);
    }
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
unsafe extern "C" {
    fn ff_system_command(window: u64, callback: u64, packet: *const u8, length: usize);
}

pub(super) fn dispatch(window: u64, request: Request) {
    #[cfg(windows)]
    if matches!(request.operation(), Operation::Camera | Operation::Barcodes) {
        super::native::camera_request(window, &request);
        return;
    }
    #[cfg(all(windows, feature = "network"))]
    if request.operation() == Operation::WebSocket {
        sockets::dispatch(window, request);
        return;
    }
    if request.operation() == Operation::Random {
        finish(window, request.action, random(request.fields()));
        return;
    }
    #[cfg(all(
        feature = "db",
        any(
            windows,
            target_vendor = "apple",
            target_os = "linux",
            target_os = "android"
        )
    ))]
    if request.operation() == Operation::RecordStore {
        records::dispatch(window, request);
        return;
    }
    #[cfg(feature = "transfer")]
    if matches!(request.operation(), Operation::Transfer | Operation::Upload) {
        dispatch_durable(window, request);
        return;
    }
    #[cfg(feature = "share-inbox")]
    if request.operation() == Operation::ShareInbox {
        dispatch_durable(window, request);
        return;
    }
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
    {
        let packet = request.encode();
        if packet.len() > MAX_PACKET_BYTES {
            finish(
                window,
                request.action,
                Reply::error(Status::Failed, "System command exceeds its size limit"),
            );
        } else {
            unsafe { ff_system_command(window, request.action, packet.as_ptr(), packet.len()) };
        }
    }
    #[cfg(target_os = "windows")]
    if let Some(reply) = windows::execute(window, &request) {
        finish(window, request.action, reply);
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android",
        target_os = "windows"
    )))]
    finish(
        window,
        request.action,
        Reply::unavailable(request.operation()),
    );
}

#[cfg(any(feature = "transfer", feature = "share-inbox"))]
fn dispatch_durable(window: u64, request: Request) {
    let callback = request.action;
    let spawn = std::thread::Builder::new()
        .name("ffcrate-files".into())
        .spawn(move || {
            let response = (|| {
                let (namespace, fields) = request
                    .fields()
                    .split_first()
                    .ok_or("Missing application namespace")?;
                if namespace.is_empty()
                    || namespace.len() > 100
                    || namespace.starts_with('.')
                    || !namespace
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"-._".contains(&byte))
                {
                    return Err("Invalid application namespace".into());
                }
                #[cfg(all(feature = "mobile", any(target_os = "ios", target_os = "android")))]
                let paths = super::mobile_paths();
                #[cfg(not(all(
                    feature = "mobile",
                    any(target_os = "ios", target_os = "android")
                )))]
                let paths = ffcrate_files::Paths::desktop(namespace);
                let paths = paths.map_err(|error| error.to_string())?;
                let data = paths.data.path();
                match request.operation() {
                    #[cfg(feature = "transfer")]
                    Operation::Transfer => {
                        ffcrate_transfer::Queue::open(data.join("transfers").join(namespace))
                            .map(|queue| {
                                #[cfg(any(
                                    target_os = "macos",
                                    target_os = "windows",
                                    target_os = "ios",
                                    target_os = "android"
                                ))]
                                if let Some(reply) = queue.request_background(
                                    namespace,
                                    fields,
                                    &super::background_transfer::SystemDownloads,
                                ) {
                                    return reply;
                                }
                                if fields
                                    .first()
                                    .is_some_and(|verb| verb == "enqueue_background")
                                {
                                    return Reply::unavailable(Operation::Transfer);
                                }
                                queue.request(fields)
                            })
                            .map_err(|error| error.to_string())
                    }
                    #[cfg(feature = "share-inbox")]
                    Operation::ShareInbox => ffcrate_share::Inbox::open(inbox_directory(data))
                        .map(|inbox| inbox.request(fields))
                        .map_err(|error| error.to_string()),
                    #[cfg(feature = "transfer")]
                    Operation::Upload => {
                        #[cfg(any(
                            target_os = "macos",
                            target_os = "ios",
                            target_os = "android",
                            windows
                        ))]
                        {
                            ffcrate_transfer::upload::UploadQueue::open(
                                data.join("uploads").join(namespace),
                            )
                            .map(|queue| {
                                if let Some(reply) = queue
                                    .request_background(fields, &background_upload::SystemUploads)
                                {
                                    return reply;
                                }
                                queue.request(fields)
                            })
                            .map_err(|error| error.to_string())
                        }
                        #[cfg(not(any(
                            target_os = "macos",
                            target_os = "ios",
                            target_os = "android",
                            windows
                        )))]
                        {
                            Ok(Reply::unavailable(Operation::Upload))
                        }
                    }
                    _ => Ok(Reply::unavailable(request.operation())),
                }
            })()
            .unwrap_or_else(|error: String| Reply::error(Status::Failed, error));
            finish(window, callback, response);
        });
    if spawn.is_err() {
        finish(
            window,
            callback,
            Reply::error(Status::Failed, "Could not start a file service worker"),
        );
    }
}

#[cfg(feature = "share-inbox")]
fn inbox_directory(data: &std::path::Path) -> std::path::PathBuf {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        unsafe extern "C" {
            fn ff_apple_share_group_path() -> *const std::ffi::c_char;
        }
        let path = unsafe { ff_apple_share_group_path() };
        if !path.is_null()
            && let Ok(path) = unsafe { std::ffi::CStr::from_ptr(path) }.to_str()
        {
            return std::path::Path::new(path).join("ffcrate-incoming");
        }
    }
    data.join("ffcrate-incoming")
}

/// Called on the Apple file-receive queue while the host retains the file access grant.
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn ffcrate_open_apple_documents(packet: *const u8, len: usize) -> bool {
    #[cfg(feature = "share-inbox")]
    {
        let result = (|| {
            if packet.is_null() || len > MAX_PACKET_BYTES {
                return None;
            }
            let packet =
                std::str::from_utf8(unsafe { std::slice::from_raw_parts(packet, len) }).ok()?;
            let (namespace, fields) = crate::system::wire::read(packet)?;
            if namespace.is_empty()
                || namespace.starts_with('.')
                || !namespace
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-._".contains(&byte))
            {
                return None;
            }
            let triples = fields.chunks_exact(3);
            if !triples.remainder().is_empty() {
                return None;
            }
            let files = triples
                .map(|file| ffcrate_share::Attachment {
                    name: file[0].clone(),
                    media_type: file[1].clone(),
                    source: file[2].clone(),
                })
                .collect::<Vec<_>>();
            #[cfg(all(feature = "mobile", target_os = "ios"))]
            let paths = super::mobile_paths();
            #[cfg(not(all(feature = "mobile", target_os = "ios")))]
            let paths = ffcrate_files::Paths::desktop(namespace);
            let paths = paths.ok()?;
            ffcrate_share::Inbox::open(inbox_directory(paths.data.path()))
                .ok()?
                .receive("", "", "", &files)
                .ok()
        })();
        result.is_some()
    }
    #[cfg(not(feature = "share-inbox"))]
    {
        let _ = (packet, len);
        false
    }
}

fn random(fields: &[String]) -> Reply {
    let Some(size) = fields
        .first()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|size| *size <= 32_768)
    else {
        return Reply::error(Status::Failed, "Invalid random byte count");
    };
    let mut buffer = vec![0; size];
    match crate::crypto::secure_random(&mut buffer) {
        Ok(()) => {
            let mut hex = String::with_capacity(size * 2);
            for byte in buffer {
                write!(hex, "{byte:02x}").unwrap();
            }
            Reply::ready(vec![hex])
        }
        Err(error) => Reply::error(Status::Failed, error.to_string()),
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;
    use std::collections::BTreeSet;

    #[repr(C)]
    struct Power {
        ac_line: u8,
        flags: u8,
        percent: u8,
        saver: u8,
        lifetime: u32,
        full_lifetime: u32,
    }

    #[repr(C)]
    struct Memory {
        length: u32,
        load: u32,
        total: u64,
        available: u64,
        committed: u64,
        available_commit: u64,
        virtual_total: u64,
        virtual_available: u64,
        virtual_extended: u64,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemPowerStatus(status: *mut Power) -> i32;
        fn GlobalMemoryStatusEx(status: *mut Memory) -> i32;
        fn SetThreadExecutionState(flags: u32) -> u32;
    }

    static OWNERS: Mutex<BTreeSet<(u64, u64)>> = Mutex::new(BTreeSet::new());

    pub(super) fn execute(window: u64, request: &Request) -> Option<Reply> {
        Some(match request.operation() {
            Operation::Capabilities => {
                let values = [
                    Operation::Battery,
                    Operation::Device,
                    Operation::AcquireDisplay,
                    Operation::ReleaseDisplay,
                    Operation::Random,
                    Operation::LaunchIntent,
                ]
                .into_iter()
                .chain(platform_windows::capabilities())
                .chain(super::super::native::camera_capabilities());
                #[cfg(any(feature = "audio", feature = "video"))]
                let values = values.chain(super::super::native::playback_capabilities());
                #[cfg(feature = "network")]
                let values = values.chain([Operation::WebSocket]);
                Reply::ready(values.map(|operation| operation.name().into()).collect())
            }
            Operation::Battery => battery(),
            Operation::Device => device(),
            Operation::AcquireDisplay | Operation::ReleaseDisplay => wake(window, request),
            Operation::LaunchIntent => settings(request.fields()),
            #[cfg(any(feature = "audio", feature = "video"))]
            Operation::PlayerOpen
            | Operation::PlayerControl
            | Operation::PlayerStatus
            | Operation::PlayerClose => super::super::native::playback(window, request),
            _ => return platform_windows::execute(window, request),
        })
    }

    fn settings(fields: &[String]) -> Reply {
        let [kind, page] = fields else {
            return Reply::unavailable(Operation::LaunchIntent);
        };
        if kind != "settings" {
            return Reply::unavailable(Operation::LaunchIntent);
        }
        let url = match page.as_str() {
            "application" => "ms-settings:appsfeatures",
            "location" => "ms-settings:privacy-location",
            "network" => "ms-settings:network-status",
            "bluetooth" => "ms-settings:bluetooth",
            "battery" => "ms-settings:batterysaver",
            "notifications" => "ms-settings:notifications",
            _ => return Reply::error(Status::Failed, "Unknown settings page"),
        };
        match super::super::native::open_browser(url) {
            Ok(()) => Reply::ready(Vec::new()),
            Err(_) => Reply::error(Status::Failed, "Windows could not open this settings page"),
        }
    }

    fn battery() -> Reply {
        let mut status = std::mem::MaybeUninit::uninit();
        if unsafe { GetSystemPowerStatus(status.as_mut_ptr()) } == 0 {
            return Reply::error(Status::Failed, "Windows battery state is unavailable");
        }
        let status = unsafe { status.assume_init() };
        let state = match (status.flags, status.percent, status.ac_line) {
            (255, _, _) => "unknown",
            (flags, _, _) if flags & 128 != 0 => "none",
            (_, 100, 1) => "full",
            (flags, _, _) if flags & 8 != 0 => "charging",
            (_, _, 0) => "discharging",
            _ => "unknown",
        };
        let charge = (status.percent <= 100 && state != "none")
            .then(|| (status.percent as f32 / 100.0).to_string())
            .unwrap_or_default();
        Reply::ready(vec![charge, state.into(), (status.saver & 1).to_string()])
    }

    fn device() -> Reply {
        let mut memory: Memory = unsafe { std::mem::zeroed() };
        memory.length = std::mem::size_of::<Memory>() as u32;
        let memory = (unsafe { GlobalMemoryStatusEx(&mut memory) } != 0)
            .then(|| memory.total.to_string())
            .unwrap_or_default();
        Reply::ready(vec![
            "windows".into(),
            String::new(),
            String::new(),
            String::new(),
            std::env::consts::ARCH.into(),
            std::thread::available_parallelism()
                .ok()
                .map_or_else(String::new, |count| count.to_string()),
            memory,
        ])
    }

    fn wake(window: u64, request: &Request) -> Reply {
        let Some(owner) = request
            .fields()
            .first()
            .and_then(|field| field.parse::<u64>().ok())
        else {
            return Reply::error(Status::Failed, "Invalid display owner");
        };
        let Ok(mut owners) = OWNERS.lock() else {
            return Reply::error(Status::Failed, "Display state is unavailable");
        };
        let mut next = owners.clone();
        let key = (window, owner);
        if request.operation() == Operation::AcquireDisplay {
            next.insert(key);
        } else {
            next.remove(&key);
        }
        if owners.is_empty() != next.is_empty() && !set_awake(!next.is_empty()) {
            return Reply::error(
                Status::Failed,
                "Windows could not change display power settings",
            );
        }
        *owners = next;
        Reply::ready(Vec::new())
    }

    fn set_awake(awake: bool) -> bool {
        const CONTINUOUS: u32 = 0x8000_0000;
        const DISPLAY_REQUIRED: u32 = 2;
        (unsafe { SetThreadExecutionState(CONTINUOUS | if awake { DISPLAY_REQUIRED } else { 0 }) })
            != 0
    }

    pub(super) fn close(window: u64) {
        platform_windows::close(window);
        platform_windows::remove_lifecycle(window);
        super::super::native::close_gl(window);
        if let Ok(mut owners) = OWNERS.lock() {
            let awake = !owners.is_empty();
            owners.retain(|(id, _)| *id != window);
            if awake && owners.is_empty() {
                set_awake(false);
            }
        }
    }
}

pub(super) fn close(window: u64) {
    #[cfg(all(windows, feature = "network"))]
    sockets::close(window);
    #[cfg(all(
        feature = "db",
        any(
            windows,
            target_vendor = "apple",
            target_os = "linux",
            target_os = "android"
        )
    ))]
    records::close(window);
    #[cfg(target_os = "windows")]
    windows::close(window);
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
    {
        const PACKET: &[u8] = b"close_window";
        unsafe { ff_system_command(window, 0, PACKET.as_ptr(), PACKET.len()) };
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android",
        target_os = "windows"
    )))]
    let _ = window;
}
