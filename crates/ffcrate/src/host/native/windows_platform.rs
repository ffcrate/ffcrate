use super::{Operation, Reply, Request, Status, finish};
use std::{
    collections::BTreeMap,
    ffi::c_void,
    ptr::null_mut,
    sync::{Mutex, OnceLock, mpsc},
    time::{Duration, Instant},
};
#[path = "windows_pdf.rs"]
mod pdf;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[repr(C)]
struct Hint {
    level: i32,
    cost: i32,
    near_limit: u8,
    over_limit: u8,
    roaming: u8,
}
type ReadHint = unsafe extern "system" fn(*mut Hint) -> u32;
static NETWORKS: Mutex<BTreeMap<u64, mpsc::Sender<()>>> = Mutex::new(BTreeMap::new());
static BRIGHTNESS: Mutex<BTreeMap<usize, u32>> = Mutex::new(BTreeMap::new());

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(path: *const u16, reserved: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn GetCurrentApplicationUserModelId(length: *mut u32, result: *mut u16) -> i32;
    fn GetCurrentPackageFullName(length: *mut u32, result: *mut u16) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn MonitorFromWindow(window: *mut c_void, flags: u32) -> *mut c_void;
    fn GetForegroundWindow() -> *mut c_void;
    fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
    fn SetWindowDisplayAffinity(window: *mut c_void, mode: u32) -> i32;
}

static LIFECYCLE: Mutex<std::collections::BTreeMap<u64, (u64, bool)>> =
    Mutex::new(std::collections::BTreeMap::new());

pub(in super::super) fn lifecycle_changed(active: bool) {
    if let Ok(mut watchers) = LIFECYCLE.lock() {
        for (window, (action, previous)) in watchers.iter_mut() {
            if active != *previous {
                *previous = active;
                finish(*window, *action, lifecycle_reply(active));
            }
        }
    }
}

pub(super) fn remove_lifecycle(window: u64) {
    if let Ok(mut watchers) = LIFECYCLE.lock() {
        watchers.remove(&window);
    }
}

fn lifecycle_reply(active: bool) -> Reply {
    Reply::ready(vec![if active { "foreground" } else { "inactive" }.into()])
}

fn lifecycle(window: u64, request: &Request) -> Reply {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
    let active = process == std::process::id();
    match request.fields().first().map(String::as_str) {
        Some("watch") => {
            if let Ok(mut watchers) = LIFECYCLE.lock() {
                watchers.insert(window, (request.action, active));
            }
            lifecycle_reply(active)
        }
        Some("stop") => {
            if let Ok(mut watchers) = LIFECYCLE.lock() {
                watchers.remove(&window);
            }
            Reply::ready(Vec::new())
        }
        Some("status") => lifecycle_reply(active),
        _ => Reply::error(Status::Failed, "Unknown lifecycle request"),
    }
}
#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        window: *mut c_void,
        verb: *const u16,
        path: *const u16,
        args: *const u16,
        directory: *const u16,
        show: i32,
    ) -> *mut c_void;
}
#[repr(C)]
struct PhysicalMonitor {
    handle: *mut c_void,
    description: [u16; 128],
}
#[link(name = "dxva2")]
unsafe extern "system" {
    fn GetNumberOfPhysicalMonitorsFromHMONITOR(monitor: *mut c_void, count: *mut u32) -> i32;
    fn GetPhysicalMonitorsFromHMONITOR(
        monitor: *mut c_void,
        count: u32,
        result: *mut PhysicalMonitor,
    ) -> i32;
    fn DestroyPhysicalMonitors(count: u32, monitors: *mut PhysicalMonitor) -> i32;
    fn GetMonitorBrightness(
        handle: *mut c_void,
        min: *mut u32,
        current: *mut u32,
        max: *mut u32,
    ) -> i32;
    fn SetMonitorBrightness(handle: *mut c_void, value: u32) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn app_model_string(read: unsafe extern "system" fn(*mut u32, *mut u16) -> i32) -> Option<String> {
    let mut length = 0;
    if unsafe { read(&mut length, null_mut()) } != 122 || !(1..=1024).contains(&length) {
        return None;
    }
    let mut value = vec![0_u16; length as usize];
    if unsafe { read(&mut length, value.as_mut_ptr()) } != 0 {
        return None;
    }
    String::from_utf16(value.get(..length.checked_sub(1)? as usize)?).ok()
}

fn application() -> Reply {
    let full_name = app_model_string(GetCurrentPackageFullName).unwrap_or_default();
    let mut identity = full_name.split('_');
    let package = identity.next().filter(|name| !name.is_empty());
    let version = identity.next().unwrap_or("");
    let executable = std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .map(str::to_owned)
        })
        .unwrap_or_default();
    let id = app_model_string(GetCurrentApplicationUserModelId).unwrap_or_else(|| {
        option_env!("FFCRATE_APPLICATION_ID")
            .unwrap_or(&executable)
            .to_owned()
    });
    Reply::ready(vec![
        id,
        option_env!("FFCRATE_APPLICATION_NAME")
            .or(package)
            .unwrap_or(&executable)
            .to_owned(),
        if version.is_empty() {
            option_env!("FFCRATE_APPLICATION_VERSION").unwrap_or("")
        } else {
            version
        }
        .into(),
        option_env!("FFCRATE_BUILD_NUMBER")
            .or_else(|| version.split('.').nth(2))
            .unwrap_or("")
            .into(),
    ])
}

fn reader() -> Option<ReadHint> {
    static READ: OnceLock<Option<ReadHint>> = OnceLock::new();
    *READ.get_or_init(|| unsafe {
        let module = LoadLibraryExW(wide("iphlpapi.dll").as_ptr(), null_mut(), 0x800);
        if module.is_null() {
            return None;
        }
        let function = GetProcAddress(module, c"GetNetworkConnectivityHint".as_ptr().cast());
        (!function.is_null()).then(|| std::mem::transmute::<*mut c_void, ReadHint>(function))
    })
}

fn hint() -> Option<Hint> {
    let mut hint = Hint::default();
    (unsafe { reader()?(&mut hint) } == 0).then_some(hint)
}

fn network(hint: Hint) -> Reply {
    let (connected, internet, constrained) = match hint.level {
        1 => ("0", "0", "0"),
        2 => ("1", "0", ""),
        3 => ("1", "1", "0"),
        4 => ("1", "0", "1"),
        _ => ("", "", ""),
    };
    let metered = match hint.cost {
        1 => "0",
        2 | 3 => "1",
        _ => "",
    };
    Reply::ready(
        [connected, internet, metered, constrained, ""]
            .map(str::to_owned)
            .to_vec(),
    )
}

pub(super) fn close(window: u64) {
    if let Some(watch) = NETWORKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&window)
    {
        let _ = watch.send(());
    }
}

pub(super) fn capabilities() -> Vec<Operation> {
    let mut values = vec![
        Operation::Application,
        Operation::Brightness,
        Operation::Print,
        Operation::Pdf,
        Operation::Snapshot,
        Operation::Clipboard,
        Operation::Lifecycle,
        Operation::ScreenCapture,
        Operation::GlSurface,
    ];
    #[cfg(feature = "network")]
    values.push(Operation::NetworkProbe);
    if reader().is_some() {
        values.extend([
            Operation::Network,
            Operation::NetworkWatch,
            Operation::NetworkStop,
        ]);
    }
    values
}

pub(super) fn execute(window: u64, request: &Request) -> Option<Reply> {
    let fail = |message| Reply::error(Status::Failed, message);
    match request.operation() {
        Operation::GlSurface => Some(super::super::native::gl_request(window, request.fields())),
        Operation::Clipboard => Some(super::super::native::clipboard_request(
            window,
            request.fields(),
        )),
        Operation::Lifecycle => Some(lifecycle(window, request)),
        Operation::ScreenCapture => Some(match request.fields() {
            [verb, flag] if verb == "protect" => {
                let mode = if flag == "1" { 0x11 } else { 0 };
                if unsafe { SetWindowDisplayAffinity(super::super::native::handle(window), mode) }
                    != 0
                {
                    Reply::ready(Vec::new())
                } else {
                    fail("Windows rejected the display affinity request")
                }
            }
            _ => Reply::unavailable(Operation::ScreenCapture),
        }),
        Operation::Application => Some(application()),
        Operation::Network => {
            Some(hint().map_or_else(|| Reply::unavailable(Operation::Network), network))
        }
        Operation::NetworkWatch => {
            close(window);
            let Some(initial) = hint() else {
                return Some(Reply::unavailable(Operation::NetworkWatch));
            };
            let callback = request.action;
            let (send, receive) = mpsc::channel();
            NETWORKS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(window, send);
            let spawn = std::thread::Builder::new()
                .name("ffcrate-network".into())
                .spawn(move || {
                    let mut last = initial;
                    while receive.recv_timeout(Duration::from_secs(1))
                        == Err(mpsc::RecvTimeoutError::Timeout)
                    {
                        if let Some(observation) = hint()
                            && observation != last
                        {
                            last = observation;
                            if receive.try_recv() != Err(mpsc::TryRecvError::Empty) {
                                break;
                            }
                            finish(window, callback, network(observation));
                        }
                    }
                });
            if spawn.is_err() {
                close(window);
                return Some(fail("Could not start the network observer"));
            }
            Some(network(initial))
        }
        Operation::NetworkStop => {
            close(window);
            Some(Reply::ready(Vec::new()))
        }
        Operation::Brightness => Some(brightness(window, request)),
        Operation::Print => Some(print(window, request)),
        Operation::Pdf => {
            let callback = request.action;
            let fields = request.fields().to_vec();
            let work = std::thread::Builder::new()
                .name("ffcrate-pdf".into())
                .spawn(move || {
                    finish(
                        window,
                        callback,
                        pdf::document(&fields)
                            .map_or_else(|error| Reply::error(Status::Failed, error), Reply::ready),
                    );
                });
            if work.is_err() {
                Some(fail("Could not start the PDF worker"))
            } else {
                None
            }
        }
        Operation::Snapshot => {
            let [x, y, width, height] = request.fields() else {
                return Some(fail("Invalid snapshot region"));
            };
            let coords: std::result::Result<Vec<f32>, _> = [x, y, width, height]
                .map(|text| text.parse())
                .into_iter()
                .collect();
            let Ok(coords) = coords else {
                return Some(fail("Invalid snapshot region"));
            };
            let Some(image) = super::super::native::capture_region(
                window,
                crate::Rect::new(coords[0], coords[1], coords[2], coords[3]),
            ) else {
                return Some(fail("Could not capture visible component pixels"));
            };
            let callback = request.action;
            let work = std::thread::Builder::new()
                .name("ffcrate-snapshot".into())
                .spawn(move || {
                    let reply = fresh_image_path("snapshot")
                        .and_then(|path| {
                            if let Err(error) = std::fs::write(&path, image.encode_png()) {
                                let _ = std::fs::remove_file(&path);
                                return Err(error.to_string());
                            }
                            Ok(vec![
                                path.to_string_lossy().into_owned(),
                                image.width().to_string(),
                                image.height().to_string(),
                            ])
                        })
                        .map_or_else(|error| Reply::error(Status::Failed, error), Reply::ready);
                    finish(window, callback, reply);
                });
            if work.is_err() {
                Some(fail("Could not start the snapshot worker"))
            } else {
                None
            }
        }
        #[cfg(feature = "network")]
        Operation::NetworkProbe => {
            let [url, duration, mode] = request.fields() else {
                return Some(fail("Invalid probe settings"));
            };
            let url = url.clone();
            let duration =
                Duration::from_millis(duration.parse::<u64>().unwrap_or(5000).clamp(250, 30_000));
            let graphql = mode == "graphql";
            let callback = request.action;
            let result = std::thread::Builder::new()
                .name("ffcrate-network-probe".into())
                .spawn(move || {
                    let before = Instant::now();
                    let reply = match ffcrate_http::probe(&url, duration, graphql) {
                        Ok((status, body)) => Reply::ready(vec![
                            status.to_string(),
                            before.elapsed().as_millis().to_string(),
                            if graphql {
                                if crate::network::graphql_ready(&body) {
                                    "1"
                                } else {
                                    "0"
                                }
                            } else {
                                ""
                            }
                            .into(),
                        ]),
                        Err(error) => Reply::error(Status::Failed, error),
                    };
                    finish(window, callback, reply);
                });
            if result.is_err() {
                return Some(fail("Could not start the probe"));
            }
            None
        }
        operation => Some(Reply::unavailable(operation)),
    }
}

fn fresh_image_path(kind: &str) -> Result<std::path::PathBuf, String> {
    use std::fmt::Write;
    let mut random = [0_u8; 16];
    crate::crypto::secure_random(&mut random).map_err(|error| error.to_string())?;
    let mut name = format!("ffcrate-{kind}-");
    for byte in random {
        write!(name, "{byte:02x}").unwrap();
    }
    let path = std::env::temp_dir().join(format!("{name}.png"));
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| error.to_string())?;
    Ok(path)
}

fn print(window: u64, request: &Request) -> Reply {
    let Some(path) = request.fields().first() else {
        return Reply::error(Status::Failed, "Expected a local PDF");
    };
    let file = std::path::Path::new(path);
    if path.contains('\0')
        || !file.is_absolute()
        || !file.is_file()
        || !file
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
    {
        return Reply::error(Status::Failed, "Expected a local PDF");
    }
    let opened = unsafe {
        ShellExecuteW(
            super::super::native::handle(window),
            wide("print").as_ptr(),
            wide(path).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    if opened as isize > 32 {
        Reply::ready(Vec::new())
    } else {
        Reply::error(Status::Failed, "No PDF print handler is available")
    }
}

fn brightness(window: u64, request: &Request) -> Reply {
    struct Monitors(Vec<PhysicalMonitor>);
    impl Drop for Monitors {
        fn drop(&mut self) {
            unsafe {
                DestroyPhysicalMonitors(self.0.len() as u32, self.0.as_mut_ptr());
            }
        }
    }
    let unsupported = || Reply::unavailable(Operation::Brightness);
    let hwnd = super::super::native::handle(window);
    if hwnd.is_null() {
        return unsupported();
    }
    let monitor = unsafe { MonitorFromWindow(hwnd, 2) };
    let mut count = 0;
    if monitor.is_null()
        || unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count) } == 0
        || count == 0
        || count > 32
    {
        return unsupported();
    }
    let mut devices: Vec<_> = (0..count)
        .map(|_| PhysicalMonitor {
            handle: null_mut(),
            description: [0; 128],
        })
        .collect();
    if unsafe { GetPhysicalMonitorsFromHMONITOR(monitor, count, devices.as_mut_ptr()) } == 0 {
        return unsupported();
    }
    let devices = Monitors(devices);
    let handle = devices.0[0].handle;
    let (mut minimum, mut current, mut maximum) = (0, 0, 0);
    if unsafe { GetMonitorBrightness(handle, &mut minimum, &mut current, &mut maximum) } == 0
        || maximum <= minimum
    {
        return unsupported();
    }
    let mut values = BRIGHTNESS.lock().unwrap_or_else(|e| e.into_inner());
    let next = match request.fields() {
        [verb, amount] if verb == "set" => {
            let Some(amount) = amount
                .parse::<f64>()
                .ok()
                .filter(|x| (0.0..=1.0).contains(x))
            else {
                return Reply::error(Status::Failed, "Invalid brightness");
            };
            let selected = minimum + (amount * f64::from(maximum - minimum)).round() as u32;
            if unsafe { SetMonitorBrightness(handle, selected) } == 0 {
                return Reply::error(Status::Failed, "Display rejected brightness");
            }
            values.entry(monitor as usize).or_insert(current);
            selected
        }
        [verb] if verb == "restore" => {
            let Some(saved) = values.get(&(monitor as usize)).copied() else {
                return Reply::ready(vec![
                    (current.saturating_sub(minimum) as f64 / f64::from(maximum - minimum))
                        .to_string(),
                ]);
            };
            let saved = saved.clamp(minimum, maximum);
            if unsafe { SetMonitorBrightness(handle, saved) } == 0 {
                return Reply::error(Status::Failed, "Display rejected brightness");
            }
            values.remove(&(monitor as usize));
            saved
        }
        _ => current,
    };
    Reply::ready(vec![
        (next.saturating_sub(minimum) as f64 / f64::from(maximum - minimum)).to_string(),
    ])
}
