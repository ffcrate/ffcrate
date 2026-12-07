//! Inline camera surfaces drawn independently from the application canvas.
use super::{
    BeginPaint, BitmapInfo, CreateWindowExW, DefWindowProcW, DestroyWindow, EndPaint, FillRect,
    GetClientRect, GetModuleHandleW, GetStockObject, GetWindowLongPtrW, Handle, InvalidateRect,
    PostMessageW, RegisterClassExW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, USERDATA, WM_NCHITTEST, WinRect, WndClass, handle, null, null_mut, wide,
};
use crate::{
    Rect,
    system::{Operation, Reply, Request, Status},
};
use ffcrate_media::{BarcodeFormat, Luma, scan_luma};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[path = "windows_camera/capture.rs"]
mod capture;

const CLASS: &str = "FFCrate_CameraPreview";
const FRAME_READY: u32 = 0x8473;
const FORMATS: [BarcodeFormat; 4] = [
    BarcodeFormat::Qr,
    BarcodeFormat::Ean8,
    BarcodeFormat::Ean13,
    BarcodeFormat::UpcA,
];

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowRgn(window: Handle, region: Handle, redraw: i32) -> i32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> Handle;
    fn StretchDIBits(
        dc: Handle,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        source_x: i32,
        source_y: i32,
        source_width: i32,
        source_height: i32,
        bits: *const u8,
        info: *const BitmapInfo,
        usage: u32,
        operation: u32,
    ) -> i32;
}

thread_local! {
    static CAMERAS: RefCell<BTreeMap<(u64, u64), Preview>> = const { RefCell::new(BTreeMap::new()) };
}

#[derive(Default)]
struct CaptureState {
    closed: AtomicBool,
    scanning: AtomicBool,
    frame: Mutex<Option<Arc<capture::Frame>>>,
    failed: Mutex<Option<Reply>>,
}

struct Preview {
    child: Handle,
    state: Arc<CaptureState>,
    projection: Option<(WinRect, WinRect)>,
}

pub(in super::super) fn capabilities() -> impl Iterator<Item = Operation> {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    let available = *AVAILABLE.get_or_init(|| {
        ["mfplat.dll", "mf.dll", "mfreadwrite.dll"]
            .into_iter()
            .all(|library| super::windows_com::SystemLibrary::open(library).is_ok())
    });
    [Operation::Camera, Operation::Barcodes]
        .into_iter()
        .filter(move |_| available)
}

pub(in super::super) fn dispatch(window: u64, request: &Request) {
    let callback = request.action;
    if let Some(reply) = execute(window, request) {
        super::super::system::finish(window, callback, reply);
    }
}

fn execute(window: u64, request: &Request) -> Option<Reply> {
    let fields = request.fields();
    if request.operation() == Operation::Barcodes {
        return scan(window, request.action, fields);
    }
    let [command, facing, id] = fields else {
        return Some(Reply::unavailable(Operation::Camera));
    };
    let Ok(id) = id.parse::<u64>() else {
        return Some(failed("Invalid camera surface identity"));
    };
    let key = (window, id);
    if command == "close_inline" {
        CAMERAS.with(|cameras| cameras.borrow_mut().remove(&key));
        return Some(Reply::ready(Vec::new()));
    }
    if command != "inline" || !matches!(facing.as_str(), "front" | "back") {
        return Some(Reply::unavailable(Operation::Camera));
    }
    let front = facing == "front";
    let owner = handle(window);
    if owner.is_null() {
        return Some(failed("Camera window is unavailable"));
    }
    CAMERAS.with(|cameras| {
        let mut cameras = cameras.borrow_mut();
        if cameras.get(&key).is_some_and(|preview| {
            preview
                .state
                .failed
                .lock()
                .is_ok_and(|error| error.is_none())
        }) {
            return Some(failed("Close the active camera before opening it again"));
        }
        cameras.remove(&key);
        if cameras.len() >= 8 {
            return Some(failed("Camera preview limit reached"));
        }
        let Some(preview) = Preview::new(owner) else {
            return Some(failed("Could not create the camera surface"));
        };
        let (state, child) = (Arc::clone(&preview.state), preview.child as usize);
        let callback = request.action;
        let spawned = std::thread::Builder::new()
            .name("ffcrate-camera".into())
            .spawn(move || {
                let mut opening = true;
                let result = capture_frames(child, &state, front, || {
                    opening = false;
                    super::super::system::finish(window, callback, Reply::ready(Vec::new()));
                });
                let reply = result.err().map_or_else(
                    || Reply::error(Status::Cancelled, "Camera was closed"),
                    camera_error,
                );
                if opening {
                    super::super::system::finish(window, callback, reply.clone());
                }
                if let Ok(mut error) = state.failed.lock() {
                    *error = Some(reply);
                }
            });
        if spawned.is_err() {
            return Some(failed("Could not start the camera worker"));
        }
        cameras.insert(key, preview);
        unsafe { InvalidateRect(owner, null(), 0) };
        None
    })
}

fn capture_frames(
    child: usize,
    state: &CaptureState,
    front: bool,
    mut ready: impl FnMut(),
) -> super::windows_com::Result<()> {
    use std::sync::mpsc::RecvTimeoutError;
    let camera = capture::Reader::open(front)?;
    let mut first = true;
    while !state.closed.load(Ordering::Acquire) {
        camera.request()?;
        let deadline = Instant::now() + Duration::from_secs(8);
        let frame = loop {
            match camera.frames.recv_timeout(Duration::from_millis(100)) {
                Ok(frame) => break frame?,
                Err(_) if state.closed.load(Ordering::Acquire) => return Ok(()),
                Err(RecvTimeoutError::Timeout) if Instant::now() < deadline => continue,
                _ => return Err(0x800705b4_u32 as i32),
            }
        };
        if let Some(frame) = frame {
            if let Ok(mut latest) = state.frame.lock() {
                *latest = Some(Arc::new(frame));
            }
            if first {
                first = false;
                ready();
            }
            unsafe { PostMessageW(child as Handle, FRAME_READY, 0, 0) };
        }
    }
    Ok(())
}

fn scan(window: u64, callback: u64, fields: &[String]) -> Option<Reply> {
    let Some((id, names)) = fields
        .split_first()
        .and_then(|(id, names)| Some((id.parse::<u64>().ok()?, names)))
    else {
        return Some(failed("Invalid barcode request"));
    };
    let formats = names
        .iter()
        .filter_map(|name| FORMATS.into_iter().find(|format| format.name() == name))
        .collect::<Vec<_>>();
    if formats.len() != names.len() {
        return Some(Reply::error(
            Status::Unsupported,
            "Windows camera supports QR, EAN-8, EAN-13, and UPC-A",
        ));
    }
    let state = CAMERAS.with(|cameras| {
        cameras
            .borrow()
            .get(&(window, id))
            .map(|preview| Arc::clone(&preview.state))
    });
    let Some(state) = state else {
        return Some(failed("This camera preview is inactive"));
    };
    if let Some(error) = state.failed.lock().ok().and_then(|error| error.clone()) {
        return Some(error);
    }
    let Some(frame) = state.frame.lock().ok().and_then(|frame| frame.clone()) else {
        return Some(failed("The preview has no frame yet"));
    };
    if state.scanning.swap(true, Ordering::AcqRel) {
        return Some(failed("Barcode recognition is already running"));
    }
    let worker_state = Arc::clone(&state);
    let spawned = std::thread::Builder::new()
        .name("ffcrate-barcode".into())
        .spawn(move || {
            let intensity = frame
                .pixels
                .chunks_exact(4)
                .map(|pixel| {
                    ((29 * u16::from(pixel[0])
                        + 150 * u16::from(pixel[1])
                        + 77 * u16::from(pixel[2]))
                        >> 8) as u8
                })
                .collect::<Vec<_>>();
            let codes = Luma::new(frame.width, frame.height, frame.width, &intensity)
                .map(|luma| scan_luma(luma, &formats))
                .unwrap_or_default();
            worker_state.scanning.store(false, Ordering::Release);
            let reply = if worker_state.closed.load(Ordering::Acquire) {
                Reply::error(Status::Cancelled, "Camera was closed")
            } else {
                Reply::ready(
                    codes
                        .into_iter()
                        .flat_map(|code| [code.format.name().into(), code.value])
                        .collect(),
                )
            };
            super::super::system::finish(window, callback, reply);
        });
    if spawned.is_err() {
        state.scanning.store(false, Ordering::Release);
        return Some(failed("Could not start barcode recognition"));
    }
    None
}

fn failed(message: &str) -> Reply {
    Reply::error(Status::Failed, message)
}
fn camera_error(code: i32) -> Reply {
    let (status, context) = match code as u32 {
        0x80070005 => (
            Status::PermissionDenied,
            "Check Windows camera privacy settings",
        ),
        0x80070490 => (Status::Unsupported, "No camera was found"),
        0x8007007e => (
            Status::Unsupported,
            "Windows Media Foundation is unavailable",
        ),
        _ => (Status::Failed, "Could not capture video from the camera"),
    };
    Reply::error(
        status,
        format!("{context}. {}", super::windows_com::message(code)),
    )
}

pub(super) fn release_window(window: u64) {
    CAMERAS.with(|cameras| {
        cameras
            .borrow_mut()
            .retain(|(owner, _), _| *owner != window)
    });
}

pub(super) fn layout(window: u64, scale: f32, frames: &[(u64, Rect, Rect)]) {
    CAMERAS.with(|cameras| {
        for ((_, id), preview) in cameras
            .borrow_mut()
            .range_mut((window, 0)..=(window, u64::MAX))
        {
            let projection = frames
                .iter()
                .find(|frame| frame.0 == *id)
                .map(|&(_, frame, clip)| (pixels(frame, scale), pixels(clip, scale)));
            if preview.projection != projection {
                preview.place(projection);
            }
        }
    });
}

fn pixels(rect: Rect, scale: f32) -> WinRect {
    WinRect {
        left: (rect.x * scale).floor() as i32,
        top: (rect.y * scale).floor() as i32,
        right: ((rect.x + rect.width) * scale).ceil() as i32,
        bottom: ((rect.y + rect.height) * scale).ceil() as i32,
    }
}

impl Preview {
    fn new(owner: Handle) -> Option<Self> {
        let name = wide(CLASS);
        let module = unsafe { GetModuleHandleW(null()) };
        let definition = WndClass {
            size: std::mem::size_of::<WndClass>() as u32,
            style: 0,
            procedure: Some(window_proc),
            class_extra: 0,
            window_extra: 0,
            module,
            large_icon: null_mut(),
            cursor: null_mut(),
            brush: null_mut(),
            menu: null(),
            name: name.as_ptr(),
            small_icon: null_mut(),
        };
        unsafe { RegisterClassExW(&definition) };
        let child = unsafe {
            CreateWindowExW(
                0,
                name.as_ptr(),
                name.as_ptr(),
                0x4400_0000,
                0,
                0,
                1,
                1,
                owner,
                null_mut(),
                module,
                null_mut(),
            )
        };
        if child.is_null() {
            return None;
        }
        let state = Arc::<CaptureState>::default();
        unsafe { SetWindowLongPtrW(child, USERDATA, Arc::as_ptr(&state) as isize) };
        Some(Self {
            child,
            state,
            projection: None,
        })
    }

    fn place(&mut self, projection: Option<(WinRect, WinRect)>) {
        self.projection = projection;
        let Some((frame, clip)) = projection else {
            unsafe { ShowWindow(self.child, 0) };
            return;
        };
        let left = frame.left.max(clip.left) - frame.left;
        let top = frame.top.max(clip.top) - frame.top;
        let right = frame.right.min(clip.right) - frame.left;
        let bottom = frame.bottom.min(clip.bottom) - frame.top;
        if right <= left || bottom <= top {
            unsafe { ShowWindow(self.child, 0) };
            return;
        }
        unsafe {
            let region = CreateRectRgn(left, top, right, bottom);
            if !region.is_null() && SetWindowRgn(self.child, region, 0) == 0 {
                super::DeleteObject(region);
            }
            SetWindowPos(
                self.child,
                null_mut(),
                frame.left,
                frame.top,
                frame.right - frame.left,
                frame.bottom - frame.top,
                SWP_NOZORDER | SWP_NOACTIVATE | 0x0040,
            );
            InvalidateRect(self.child, null(), 0);
        }
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        self.state.closed.store(true, Ordering::Release);
        unsafe { DestroyWindow(self.child) };
    }
}

unsafe extern "system" fn window_proc(window: Handle, message: u32, w: usize, l: isize) -> isize {
    match message {
        WM_NCHITTEST => -1,
        FRAME_READY => {
            unsafe { InvalidateRect(window, null(), 0) };
            0
        }
        0x0014 => 1,
        0x000f => {
            let state =
                unsafe { (GetWindowLongPtrW(window, USERDATA) as *const CaptureState).as_ref() };
            let frame =
                state.and_then(|state| state.frame.lock().ok().and_then(|latest| latest.clone()));
            let mut paint = unsafe { std::mem::zeroed() };
            let dc = unsafe { BeginPaint(window, &mut paint) };
            let mut rect = WinRect::default();
            unsafe {
                GetClientRect(window, &mut rect);
                FillRect(dc, &rect, GetStockObject(4));
            }
            if let Some(frame) = frame {
                let width = frame.width as i32;
                let height = frame.height as i32;
                let scale =
                    (rect.right as f32 / width as f32).min(rect.bottom as f32 / height as f32);
                let (w, h) = (
                    (width as f32 * scale) as i32,
                    (height as f32 * scale) as i32,
                );
                let info = BitmapInfo {
                    size: 40,
                    width,
                    height: -height,
                    planes: 1,
                    bits: 32,
                    compression: 0,
                    image_size: 0,
                    x_resolution: 0,
                    y_resolution: 0,
                    colors: 0,
                    important_colors: 0,
                    palette: 0,
                };
                unsafe {
                    StretchDIBits(
                        dc,
                        (rect.right - w) / 2,
                        (rect.bottom - h) / 2,
                        w,
                        h,
                        0,
                        0,
                        width,
                        height,
                        frame.pixels.as_ptr(),
                        &info,
                        0,
                        0x00cc0020,
                    );
                }
            }
            unsafe { EndPaint(window, &paint) };
            0
        }
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}
