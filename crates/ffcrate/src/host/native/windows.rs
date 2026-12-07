use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::c_void,
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{null, null_mut},
};

use super::{
    MenuBarExtra, NativeEvent, NativeViewport, WINDOW_PLACEMENT_CHANGED, blur,
    ffcrate_host_canvas_color, ffcrate_host_event, ffcrate_host_paint, host_cursor,
    host_window_hit,
};
use crate::{
    Affine, Canvas, Color, Cursor, FileDialog, FontTraits, ImageCrop, ImageFit, Point, Rect, Size,
    WindowControl, WindowSpec,
};

#[path = "windows_files.rs"]
mod files;
#[path = "windows_clipboard.rs"]
mod rich_clipboard;
pub(super) use rich_clipboard::request as clipboard_request;
#[path = "windows_gl.rs"]
mod gl;
pub(super) use gl::{close_window as close_gl, place as place_gl, request as gl_request};
#[path = "windows_accessibility.rs"]
mod accessibility;
use super::Session;
#[cfg(feature = "transfer")]
#[path = "windows_bits.rs"]
mod bits;
#[path = "windows_links.rs"]
mod links;
#[path = "windows_com.rs"]
mod windows_com;
#[cfg(feature = "transfer")]
pub(super) use bits::apply as background_transfer;
#[cfg(feature = "transfer")]
pub(super) use bits::{acknowledge_upload, upload as background_upload};
#[path = "windows_camera.rs"]
mod camera;
pub(super) use camera::{capabilities as camera_capabilities, dispatch as camera_request};
#[cfg(feature = "share-inbox")]
#[path = "windows_share.rs"]
mod share;
#[cfg(feature = "share-inbox")]
pub(super) use share::receive as receive_share;
#[cfg(any(feature = "audio", feature = "video"))]
#[path = "windows_media.rs"]
mod media;
#[path = "windows_tray.rs"]
mod tray;
#[cfg(feature = "webview2")]
#[path = "windows_webview2.rs"]
mod webview2;

#[cfg(feature = "webview2")]
pub(super) fn stage_webviews(id: u64, root: &crate::Node, ui: &crate::Ui) {
    webview2::stage(id, root, ui);
}

pub(super) use links::{open_browser, open_file, register_deep_link};
#[cfg(any(feature = "audio", feature = "video"))]
pub(super) use media::{capabilities as playback_capabilities, execute as playback};

pub(super) fn choose_files(window: u64, dialog: &FileDialog) -> Result<Vec<String>, String> {
    files::choose(handle(window), dialog)
}

pub(super) fn choose_directory(
    window: u64,
    title: &str,
    initial: Option<&str>,
) -> Result<Vec<String>, String> {
    files::choose_directory(handle(window), title, initial)
}

type Handle = *mut c_void;
type ResultCode = isize;
type Procedure = unsafe extern "system" fn(Handle, u32, usize, isize) -> ResultCode;
type Timer = unsafe extern "system" fn(Handle, u32, usize, u32);
const USERDATA: i32 = -21;
const STYLE: i32 = -16;
const OVERLAPPED: u32 = 0x00cf_0000;
const CAPTION: u32 = 0x00c0_0000;
const WS_POPUP: u32 = 0x8000_0000;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const SWP_NOOWNERZORDER: u32 = 0x0200;
const MONITOR_DEFAULTTONEAREST: u32 = 2;
const CLASS: &str = "FFCRATE_Desktop";
const WM_SETCURSOR: u32 = 0x0020;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCHITTEST: u32 = 0x0084;
const WM_NCMOUSEMOVE: u32 = 0x00a0;
const WM_NCLBUTTONDOWN: u32 = 0x00a1;
const WM_NCLBUTTONDBLCLK: u32 = 0x00a3;
const WM_NCMOUSELEAVE: u32 = 0x02a2;
const WM_SYSCOMMAND: u32 = 0x0112;
const SC_MAXIMIZE: usize = 0xf030;
const SC_RESTORE: usize = 0xf120;
const HTCLIENT: isize = 1;
const HTCAPTION: isize = 2;
const HTMAXBUTTON: isize = 9;
const CUSTOM_FRAME_BORDER: i32 = 1;

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct WinPoint {
    x: i32,
    y: i32,
}
#[derive(Default)]
#[repr(C)]
struct GlyphMetrics {
    width: u32,
    height: u32,
    origin: WinPoint,
    advance_x: i16,
    advance_y: i16,
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[repr(C)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[repr(C)]
struct WndClass {
    size: u32,
    style: u32,
    procedure: Option<Procedure>,
    class_extra: i32,
    window_extra: i32,
    module: Handle,
    large_icon: Handle,
    cursor: Handle,
    brush: Handle,
    menu: *const u16,
    name: *const u16,
    small_icon: Handle,
}
#[repr(C)]
struct Message {
    window: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    point: WinPoint,
    private: u32,
}
#[repr(C)]
struct Paint {
    dc: Handle,
    erase: i32,
    area: WinRect,
    restore: i32,
    update: i32,
    reserved: [u8; 32],
}
#[repr(C)]
struct TrackMouse {
    size: u32,
    flags: u32,
    window: Handle,
    hover_time: u32,
}
#[repr(C)]
struct Create {
    parameter: *mut c_void,
}
#[derive(Clone, Copy)]
#[repr(C)]
struct Placement {
    length: u32,
    flags: u32,
    show_command: u32,
    min: WinPoint,
    max: WinPoint,
    normal: WinRect,
}
#[repr(C)]
struct Monitor {
    size: u32,
    screen: WinRect,
    work: WinRect,
    flags: u32,
}
#[repr(C)]
struct NamedMonitor {
    info: Monitor,
    device: [u16; 32],
}

// DEVMODEW with the display member of its printer/display union.
#[repr(C)]
#[derive(Default)]
struct DisplayMode {
    device: [u16; 32],
    versions: [u16; 2],
    size: u16,
    driver_extra: u16,
    fields: u32,
    position: WinPoint,
    orientation: u32,
    fixed_output: u32,
    printer_options: [u16; 5],
    form: [u16; 32],
    log_pixels: u16,
    remaining: [u32; 13],
}

const _: () = assert!(size_of::<DisplayMode>() == 220);

#[repr(C)]
struct GdiStartup {
    version: u32,
    debug: *const c_void,
    suppress_thread: i32,
    suppress_codecs: i32,
}
#[repr(C)]
struct WinSize {
    width: i32,
    height: i32,
}

#[repr(C)]
struct BitmapInfo {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    compression: u32,
    image_size: u32,
    x_resolution: i32,
    y_resolution: i32,
    colors: u32,
    important_colors: u32,
    palette: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
    #[cfg(debug_assertions)]
    fn GetCurrentProcess() -> Handle;
    #[cfg(debug_assertions)]
    fn K32GetProcessMemoryInfo(process: Handle, counters: *mut ProcessMemory, size: u32) -> i32;
    fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    fn GlobalFree(memory: Handle) -> Handle;
    fn GlobalLock(memory: Handle) -> *mut c_void;
    fn GlobalUnlock(memory: Handle) -> i32;
    fn GlobalSize(memory: Handle) -> usize;
}

#[cfg(debug_assertions)]
#[repr(C)]
struct ProcessMemory {
    size: u32,
    faults: u32,
    peak_working_set: usize,
    working_set: usize,
    quota_peak_paged: usize,
    quota_paged: usize,
    quota_peak_nonpaged: usize,
    quota_nonpaged: usize,
    pagefile: usize,
    peak_pagefile: usize,
}

#[cfg(debug_assertions)]
pub(super) fn resident_bytes() -> Option<usize> {
    let size = std::mem::size_of::<ProcessMemory>() as u32;
    let mut counters: ProcessMemory = unsafe { std::mem::zeroed() };
    counters.size = size;
    (unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) } != 0)
        .then_some(counters.working_set)
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(class: *const WndClass) -> u16;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Handle,
        menu: Handle,
        module: Handle,
        parameter: *mut c_void,
    ) -> Handle;
    fn DefWindowProcW(window: Handle, message: u32, wparam: usize, lparam: isize) -> ResultCode;
    fn DestroyWindow(window: Handle) -> i32;
    fn ShowWindow(window: Handle, mode: i32) -> i32;
    fn UpdateWindow(window: Handle) -> i32;
    fn GetMessageW(message: *mut Message, window: Handle, min: u32, max: u32) -> i32;
    fn TranslateMessage(message: *const Message) -> i32;
    fn DispatchMessageW(message: *const Message) -> ResultCode;
    fn PostQuitMessage(code: i32);
    fn SetTimer(window: Handle, id: usize, period: u32, function: Option<Timer>) -> usize;
    fn KillTimer(window: Handle, id: usize) -> i32;
    #[cfg_attr(target_pointer_width = "32", link_name = "GetWindowLongW")]
    fn GetWindowLongPtrW(window: Handle, index: i32) -> isize;
    #[cfg_attr(target_pointer_width = "32", link_name = "SetWindowLongW")]
    fn SetWindowLongPtrW(window: Handle, index: i32, value: isize) -> isize;
    fn SetWindowPlacement(window: Handle, placement: *const Placement) -> i32;
    fn GetWindowPlacement(window: Handle, placement: *mut Placement) -> i32;
    fn GetClientRect(window: Handle, rect: *mut WinRect) -> i32;
    fn MonitorFromWindow(window: Handle, flags: u32) -> Handle;
    fn MonitorFromRect(rect: *const WinRect, flags: u32) -> Handle;
    fn GetMonitorInfoW(monitor: Handle, info: *mut Monitor) -> i32;
    fn EnumDisplaySettingsW(device: *const u16, mode: u32, settings: *mut DisplayMode) -> i32;
    fn SetWindowPos(
        window: Handle,
        after: Handle,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
    fn SetCapture(window: Handle) -> Handle;
    fn ReleaseCapture() -> i32;
    fn TrackMouseEvent(event: *mut TrackMouse) -> i32;
    fn GetCursorPos(point: *mut WinPoint) -> i32;
    fn WindowFromPoint(point: WinPoint) -> Handle;
    fn SendMessageW(window: Handle, message: u32, wparam: usize, lparam: isize) -> isize;
    fn SetCursor(cursor: Handle) -> Handle;
    fn LoadCursorW(module: Handle, name: *const u16) -> Handle;
    fn LoadImageW(
        module: Handle,
        name: *const u16,
        kind: u32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> Handle;
    fn SystemParametersInfoW(action: u32, param: u32, out: *mut c_void, flags: u32) -> i32;
    fn ScreenToClient(window: Handle, point: *mut WinPoint) -> i32;
    fn GetMessageExtraInfo() -> isize;
    fn GetKeyState(key: i32) -> i16;
    fn GetDpiForWindow(window: Handle) -> u32;
    fn SetProcessDpiAwarenessContext(context: Handle) -> i32;
    fn AdjustWindowRectExForDpi(
        rect: *mut WinRect,
        style: u32,
        menu: i32,
        ex: u32,
        dpi: u32,
    ) -> i32;
    fn InvalidateRect(window: Handle, rect: *const WinRect, erase: i32) -> i32;
    fn BeginPaint(window: Handle, paint: *mut Paint) -> Handle;
    fn EndPaint(window: Handle, paint: *const Paint) -> i32;
    fn FillRect(dc: Handle, rect: *const WinRect, brush: Handle) -> i32;
    fn GetActiveWindow() -> Handle;
    fn GetWindowRect(window: Handle, rect: *mut WinRect) -> i32;
    fn SetForegroundWindow(window: Handle) -> i32;
    fn IsIconic(window: Handle) -> i32;
    fn IsZoomed(window: Handle) -> i32;
    fn PostMessageW(window: Handle, message: u32, wparam: usize, lparam: isize) -> i32;
    fn OpenClipboard(owner: Handle) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, data: Handle) -> Handle;
    fn GetClipboardData(format: u32) -> Handle;
    fn GetClipboardSequenceNumber() -> u32;
    fn RegisterClipboardFormatW(format: *const u16) -> u32;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(
        window: Handle,
        attribute: u32,
        value: *const c_void,
        size: u32,
    ) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(dc: Handle) -> Handle;
    fn CreateCompatibleBitmap(dc: Handle, width: i32, height: i32) -> Handle;
    fn CreateDIBSection(
        dc: Handle,
        info: *const BitmapInfo,
        usage: u32,
        bits: *mut *mut c_void,
        section: Handle,
        offset: u32,
    ) -> Handle;
    fn GetClipBox(dc: Handle, rect: *mut WinRect) -> i32;
    fn GdiFlush() -> i32;
    fn DeleteDC(dc: Handle) -> i32;
    fn SelectObject(dc: Handle, object: Handle) -> Handle;
    fn DeleteObject(object: Handle) -> i32;
    fn CreateSolidBrush(color: u32) -> Handle;
    fn GetStockObject(index: i32) -> Handle;
    fn RoundRect(dc: Handle, left: i32, top: i32, right: i32, bottom: i32, rx: i32, ry: i32)
    -> i32;
    fn BitBlt(
        to: Handle,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        from: Handle,
        sx: i32,
        sy: i32,
        op: u32,
    ) -> i32;
    fn SaveDC(dc: Handle) -> i32;
    fn RestoreDC(dc: Handle, state: i32) -> i32;
    fn SetGraphicsMode(dc: Handle, mode: i32) -> i32;
    fn ModifyWorldTransform(dc: Handle, transform: *const Affine, mode: u32) -> i32;
    fn IntersectClipRect(dc: Handle, l: i32, t: i32, r: i32, b: i32) -> i32;
    fn CreateRoundRectRgn(left: i32, top: i32, right: i32, bottom: i32, w: i32, h: i32) -> Handle;
    fn ExtSelectClipRgn(dc: Handle, region: Handle, mode: i32) -> i32;
    fn SetBkMode(dc: Handle, mode: i32) -> i32;
    fn SetTextColor(dc: Handle, color: u32) -> u32;
    fn SetTextAlign(dc: Handle, mode: u32) -> u32;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        output: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> Handle;
    fn TextOutW(dc: Handle, x: i32, y: i32, text: *const u16, count: i32) -> i32;
    fn GetTextExtentPoint32W(dc: Handle, text: *const u16, count: i32, size: *mut WinSize) -> i32;
    fn GetGlyphOutlineW(
        dc: Handle,
        code: u32,
        format: u32,
        metrics: *mut GlyphMetrics,
        bytes: u32,
        buffer: *mut c_void,
        matrix: *const [u32; 4],
    ) -> u32;
    fn AddFontResourceExW(path: *const u16, flags: u32, reserved: *const c_void) -> i32;
}

#[link(name = "gdiplus")]
unsafe extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const GdiStartup, output: *mut c_void) -> i32;
    fn GdiplusShutdown(token: usize);
    fn GdipCreateFromHDC(dc: Handle, graphics: *mut Handle) -> i32;
    fn GdipDeleteGraphics(graphics: Handle) -> i32;
    fn GdipSetSmoothingMode(graphics: Handle, mode: i32) -> i32;
    fn GdipSetPixelOffsetMode(graphics: Handle, mode: i32) -> i32;
    fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut Handle) -> i32;
    fn GdipSetPenStartCap(pen: Handle, cap: i32) -> i32;
    fn GdipSetPenEndCap(pen: Handle, cap: i32) -> i32;
    fn GdipSetPenLineJoin(pen: Handle, join: i32) -> i32;
    fn GdipDrawLines(graphics: Handle, pen: Handle, points: *const Point, count: i32) -> i32;
    fn GdipFillPolygon(
        graphics: Handle,
        brush: Handle,
        points: *const Point,
        count: i32,
        fill_mode: i32,
    ) -> i32;
    fn GdipDeletePen(pen: Handle) -> i32;
    fn GdipCreateSolidFill(color: u32, brush: *mut Handle) -> i32;
    fn GdipCreateLineBrush(
        start: *const Point,
        end: *const Point,
        first: u32,
        last: u32,
        wrap: i32,
        brush: *mut Handle,
    ) -> i32;
    fn GdipSetLinePresetBlend(
        brush: Handle,
        colors: *const u32,
        positions: *const f32,
        count: i32,
    ) -> i32;
    fn GdipDeleteBrush(brush: Handle) -> i32;
    fn GdipFillEllipseI(graphics: Handle, brush: Handle, x: i32, y: i32, w: i32, h: i32) -> i32;
    fn GdipFillRectangle(graphics: Handle, brush: Handle, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipCreatePath(fill: i32, path: *mut Handle) -> i32;
    fn GdipAddPathArc(path: Handle, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipClosePathFigure(path: Handle) -> i32;
    fn GdipFillPath(graphics: Handle, brush: Handle, path: Handle) -> i32;
    fn GdipDeletePath(path: Handle) -> i32;
    fn GdipCreateFontFromDC(dc: Handle, font: *mut Handle) -> i32;
    fn GdipDeleteFont(font: Handle) -> i32;
    fn GdipStringFormatGetGenericTypographic(format: *mut Handle) -> i32;
    fn GdipDeleteStringFormat(format: Handle) -> i32;
    fn GdipSetTextRenderingHint(graphics: Handle, hint: i32) -> i32;
    fn GdipDrawString(
        graphics: Handle,
        text: *const u16,
        length: i32,
        font: Handle,
        layout: *const Rect,
        format: Handle,
        brush: Handle,
    ) -> i32;
    fn GdipLoadImageFromFile(path: *const u16, image: *mut Handle) -> i32;
    fn GdipDisposeImage(image: Handle) -> i32;
    fn GdipGetImageWidth(image: Handle, width: *mut u32) -> i32;
    fn GdipGetImageHeight(image: Handle, height: *mut u32) -> i32;
    #[cfg(feature = "cache")]
    fn GdipCreateBitmapFromScan0(
        width: i32,
        height: i32,
        stride: i32,
        format: i32,
        data: *const u8,
        image: *mut Handle,
    ) -> i32;
    #[cfg(feature = "cache")]
    fn GdipGetImageGraphicsContext(image: Handle, graphics: *mut Handle) -> i32;
    fn GdipCreateImageAttributes(out: *mut Handle) -> i32;
    fn GdipSetImageAttributesColorMatrix(
        attrs: Handle,
        kind: i32,
        enabled: i32,
        colors: *const f32,
        gray: *const f32,
        flags: i32,
    ) -> i32;
    fn GdipDisposeImageAttributes(attrs: Handle) -> i32;
    fn GdipDrawImageRectRectI(
        graphics: Handle,
        image: Handle,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        source_x: i32,
        source_y: i32,
        source_w: i32,
        source_h: i32,
        unit: i32,
        attributes: Handle,
        callback: Handle,
        callback_data: Handle,
    ) -> i32;
}

thread_local! {
    static WINDOWS: RefCell<BTreeMap<u64, Handle>> = const { RefCell::new(BTreeMap::new()) };
    #[cfg(not(feature = "cache"))]
    static IMAGES: RefCell<BTreeMap<String, Handle>> = const { RefCell::new(BTreeMap::new()) };
    #[cfg(feature = "cache")]
    static IMAGES: RefCell<Option<DecodedImages>> = const { RefCell::new(None) };
    static DISPLAYS: RefCell<BTreeMap<Handle, (WinRect, i32)>> = const { RefCell::new(BTreeMap::new()) };
    static CONTEXT: Cell<*mut c_void> = const { Cell::new(null_mut()) };
}

struct DecodedImage(Handle);

impl Drop for DecodedImage {
    fn drop(&mut self) {
        unsafe { GdipDisposeImage(self.0) };
    }
}

#[cfg(feature = "cache")]
struct DecodedImages {
    epoch: u64,
    limits: crate::cache::Limits,
    images: crate::cache::MemoryCache<DecodedImage>,
}

fn bitmap_dimensions(image: Handle) -> Option<(u32, u32)> {
    if image.is_null() {
        return None;
    }
    let (mut width, mut height) = (0, 0);
    let loaded = unsafe {
        GdipGetImageWidth(image, &mut width) == 0 && GdipGetImageHeight(image, &mut height) == 0
    };
    (loaded && width > 0 && height > 0 && width <= i32::MAX as u32 && height <= i32::MAX as u32)
        .then_some((width, height))
}

#[cfg(feature = "cache")]
fn load_bitmap(path: &str) -> Option<(DecodedImage, Option<u64>)> {
    let mut raw = null_mut();
    unsafe {
        if GdipLoadImageFromFile(wide(path).as_ptr(), &mut raw) != 0 || raw.is_null() {
            return None;
        }
        let source = DecodedImage(raw);
        let (width, height) = bitmap_dimensions(raw)?;
        let bytes = u64::from(width)
            .saturating_mul(u64::from(height))
            .saturating_mul(4);
        let limits = crate::assets::images::decoded_limits();
        if bytes
            > limits
                .max_item_bytes
                .unwrap_or(u64::MAX)
                .min(limits.max_total_bytes.unwrap_or(u64::MAX))
        {
            return Some((source, None));
        }
        let (w, h) = (width as i32, height as i32);
        let mut bitmap = null_mut();
        if GdipCreateBitmapFromScan0(w, h, 0, 0x000E200B, null(), &mut bitmap) != 0 {
            return Some((source, None));
        }
        let detached = DecodedImage(bitmap);
        let mut graphics = null_mut();
        if GdipGetImageGraphicsContext(bitmap, &mut graphics) != 0 {
            return None;
        }
        let result = GdipDrawImageRectRectI(
            graphics,
            raw,
            0,
            0,
            w,
            h,
            0,
            0,
            w,
            h,
            2,
            null_mut(),
            null_mut(),
            null_mut(),
        );
        GdipDeleteGraphics(graphics);
        (result == 0).then_some((detached, Some(bytes)))
    }
}

#[cfg(feature = "cache")]
fn cached_bitmap(path: &str, temporary: &mut Option<DecodedImage>) -> Handle {
    IMAGES.with(|images| {
        let limits = crate::assets::images::decoded_limits();
        let epoch = crate::assets::images::decoded_epoch();
        let mut cache = images.borrow_mut();
        if cache
            .as_ref()
            .is_none_or(|entry| entry.epoch != epoch || entry.limits != limits)
        {
            *cache = Some(DecodedImages {
                epoch,
                limits,
                images: crate::cache::MemoryCache::new(limits),
            });
        }
        let images = &mut cache.as_mut().unwrap().images;
        if let Some(image) = images.get(path) {
            return image.0;
        }
        let Some((image, bytes)) = load_bitmap(path) else {
            return null_mut();
        };
        let pointer = image.0;
        if let Some(bytes) = bytes {
            if let Err(image) = images.insert(path.to_owned(), image, bytes) {
                *temporary = Some(image);
            }
        } else {
            *temporary = Some(image);
        }
        pointer
    })
}

fn image_handle(path: &str, _temporary: &mut Option<DecodedImage>) -> Handle {
    #[cfg(feature = "cache")]
    {
        let Some(resource) = crate::assets::images::resolve(path) else {
            return null_mut();
        };
        cached_bitmap(resource.as_ref(), _temporary)
    }
    #[cfg(not(feature = "cache"))]
    {
        IMAGES.with(|images| {
            let mut images = images.borrow_mut();
            if let Some(&image) = images.get(path) {
                return image;
            }
            let mut image = null_mut();
            if unsafe { GdipLoadImageFromFile(wide(path).as_ptr(), &mut image) } != 0 {
                return null_mut();
            }
            if images.len() >= 32 {
                if let Some((_, old)) = images.pop_first() {
                    unsafe { GdipDisposeImage(old) };
                }
            }
            images.insert(path.to_owned(), image);
            image
        })
    }
}

struct Window {
    context: *mut c_void,
    id: u64,
    fullscreen: Cell<Option<(isize, Placement)>>,
    fullscreen_on_maximize: bool,
    maximized: Cell<bool>,
    supports_corner_preference: Cell<bool>,
    hover: Cell<bool>,
    caption_hover: Cell<bool>,
    high_surrogate: Cell<Option<u16>>,
    mouse_down: Cell<bool>,
    mode: WindowMode,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WindowMode {
    Standard,
    Custom,
    Popover,
    TrayHost,
}

impl WindowMode {
    fn is_top_level(self) -> bool {
        matches!(self, Self::Standard | Self::Custom)
    }

    fn corner_preference(self, fullscreen: bool) -> CornerPreference {
        if fullscreen {
            CornerPreference::DoNotRound
        } else if self == Self::Custom {
            CornerPreference::Round
        } else {
            CornerPreference::Default
        }
    }
}

#[repr(u32)]
enum CornerPreference {
    Default = 0,
    DoNotRound = 1,
    Round = 2,
}

fn set_corner_preference(window: Handle, preference: CornerPreference) -> bool {
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    // Windows 10 rejects this attribute, while the rest of the Win32 frame stays usable.
    unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const preference).cast(),
            std::mem::size_of::<CornerPreference>() as u32,
        ) >= 0
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub(super) fn handle(id: u64) -> Handle {
    WINDOWS.with(|windows| windows.borrow().get(&id).copied().unwrap_or(null_mut()))
}

fn with_window(id: u64, operation: impl FnOnce(Handle)) {
    let window = handle(id);
    if !window.is_null() {
        operation(window);
    }
}

fn send(context: *mut c_void, id: u64, event: NativeEvent, text: &str) {
    unsafe { ffcrate_host_event(context, id, event, text.as_ptr(), text.len()) }
}

unsafe extern "system" fn timer(_: Handle, _: u32, _: usize, _: u32) {
    #[cfg(any(feature = "audio", feature = "video"))]
    media::tick();
    let context = CONTEXT.with(Cell::get);
    if !context.is_null() {
        send(
            context,
            0,
            NativeEvent {
                kind: 8,
                flags: 1,
                ..Default::default()
            },
            "",
        );
    }
}

pub(super) fn run(
    context: *mut c_void,
    first: Option<(u64, &WindowSpec)>,
    extra: Option<&MenuBarExtra>,
    protocol: Option<&crate::DeepLinks>,
    _: bool,
    #[cfg(feature = "share-inbox")] share_link: Option<crate::DeepLink>,
) -> Result<(), String> {
    #[cfg(feature = "webview2")]
    let _webview2 = webview2::Apartment::new();
    let class = wide(CLASS);
    unsafe {
        SetProcessDpiAwarenessContext(-4_isize as Handle);
        let module = GetModuleHandleW(null());
        let load_icon = |size| {
            LoadImageW(
                module,
                core::ptr::without_provenance(1),
                1,
                size,
                size,
                0x8000,
            )
        };
        let definition = WndClass {
            size: std::mem::size_of::<WndClass>() as u32,
            style: 0x0003,
            procedure: Some(window_proc),
            class_extra: 0,
            window_extra: 0,
            module,
            large_icon: load_icon(32),
            cursor: LoadCursorW(null_mut(), 32512_usize as *const u16),
            brush: null_mut(),
            menu: null(),
            name: class.as_ptr(),
            small_icon: load_icon(16),
        };
        if RegisterClassExW(&definition) == 0 {
            return Err("Win32 could not register the FFCrate window class".into());
        }
        let mut token = 0;
        let input = GdiStartup {
            version: 1,
            debug: null(),
            suppress_thread: 0,
            suppress_codecs: 0,
        };
        if GdiplusStartup(&mut token, &input, null_mut()) != 0 {
            return Err("GDI+ could not start".into());
        }
        CONTEXT.with(|slot| slot.set(context));
        let run = (|| {
            let _protocol_host = if let Some(config) = protocol {
                #[cfg(not(feature = "share-inbox"))]
                let share_link = None;
                match links::ProtocolHost::start(context, config, share_link)? {
                    Some(host) => Some(host),
                    None => return Ok(()),
                }
            } else {
                None
            };
            if let Some(extra) = extra {
                tray::start(context, extra)?;
            }
            if let Some((id, spec)) = first {
                open(context, id, spec)?;
            }
            let tick = SetTimer(null_mut(), 0, 16, Some(timer));
            if tick == 0 {
                return Err("Win32 could not create the FFCrate event timer".into());
            }
            let mut message: Message = std::mem::zeroed();
            let status = loop {
                let status = GetMessageW(&mut message, null_mut(), 0, 0);
                if status <= 0 {
                    break status;
                }
                TranslateMessage(&message);
                DispatchMessageW(&message);
            };
            KillTimer(null_mut(), tick);
            if status < 0 {
                return Err("Win32 message loop failed".into());
            }
            Ok(())
        })();
        tray::stop();
        let open_windows: Vec<u64> =
            WINDOWS.with(|windows| windows.borrow().keys().copied().collect());
        for id in open_windows {
            close(id);
        }
        #[cfg(any(feature = "audio", feature = "video"))]
        media::shutdown();
        CONTEXT.with(|slot| slot.set(null_mut()));
        #[cfg(not(feature = "cache"))]
        IMAGES.with(|images| {
            for (_, image) in std::mem::take(&mut *images.borrow_mut()) {
                GdipDisposeImage(image);
            }
        });
        #[cfg(feature = "cache")]
        IMAGES.with(|images| {
            images.borrow_mut().take();
        });
        GdiplusShutdown(token);
        run
    }
}

pub(super) fn reduced_motion() -> bool {
    let mut animation = 1_i32;
    let ok = unsafe { SystemParametersInfoW(0x1042, 0, (&mut animation as *mut i32).cast(), 0) };
    ok != 0 && animation == 0
}

pub(super) fn open(context: *mut c_void, id: u64, spec: &WindowSpec) -> Result<(), String> {
    let mode = if spec.custom_chrome {
        WindowMode::Custom
    } else {
        WindowMode::Standard
    };
    let hwnd = create_window(context, id, spec, mode)?;
    unsafe {
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
    }
    if spec.fullscreen {
        toggle_fullscreen(id);
    }
    Ok(())
}

fn create_window(
    context: *mut c_void,
    id: u64,
    spec: &WindowSpec,
    mode: WindowMode,
) -> Result<Handle, String> {
    let mut descriptor = (context, id, mode, spec.fullscreen_on_maximize);
    let name = wide(CLASS);
    let title = wide(&spec.title);
    let (style, extended, owner, x, y, width, height) = match mode {
        WindowMode::Popover => {
            let (rect, owner) = tray::location(spec.width, spec.height)?;
            (
                0x8000_0000,
                0x88,
                owner,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
            )
        }
        WindowMode::TrayHost => (0x8000_0000, 0x80, null_mut(), 0, 0, 0, 0),
        _ => (
            if mode == WindowMode::Custom {
                OVERLAPPED & !CAPTION
            } else {
                OVERLAPPED
            },
            0,
            null_mut(),
            i32::MIN,
            i32::MIN,
            spec.width.clamp(360, 32000) as i32,
            spec.height.clamp(260, 32000) as i32,
        ),
    };
    #[cfg(any(feature = "webview2", feature = "video"))]
    let style = style | 0x0200_0000; // WS_CLIPCHILDREN
    let hwnd = unsafe {
        CreateWindowExW(
            extended,
            name.as_ptr(),
            title.as_ptr(),
            style,
            x,
            y,
            width,
            height,
            owner,
            null_mut(),
            GetModuleHandleW(null()),
            (&raw mut descriptor).cast(),
        )
    };
    if hwnd.is_null() {
        return Err("Win32 could not open the window".into());
    }
    if mode.is_top_level() {
        let supports_corner_preference =
            set_corner_preference(hwnd, mode.corner_preference(spec.fullscreen));
        let data = unsafe { &*(GetWindowLongPtrW(hwnd, USERDATA) as *const Window) };
        data.supports_corner_preference
            .set(supports_corner_preference);
        let border = if mode == WindowMode::Custom && supports_corner_preference {
            CUSTOM_FRAME_BORDER
        } else {
            0
        };
        size_initial_window(hwnd, mode, width, height, border);
    }
    Ok(hwnd)
}

fn size_initial_window(hwnd: Handle, mode: WindowMode, width: i32, height: i32, border: i32) {
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let scale = dpi as f32 / 96.0;
    let mut frame = WinRect {
        right: (width as f32 * scale).round() as i32 + 2 * border,
        bottom: (height as f32 * scale).round() as i32 + 2 * border,
        ..WinRect::default()
    };
    if mode == WindowMode::Standard {
        // WindowSpec sizes describe the logical client area.
        unsafe { AdjustWindowRectExForDpi(&mut frame, OVERLAPPED, 0, 0, dpi) };
    }
    let (mut width, mut height) = (frame.right - frame.left, frame.bottom - frame.top);
    let mut position = WinRect::default();
    let mut monitor = Monitor {
        size: std::mem::size_of::<Monitor>() as u32,
        screen: WinRect::default(),
        work: WinRect::default(),
        flags: 0,
    };
    let fits_work_area = unsafe {
        GetWindowRect(hwnd, &mut position) != 0
            && GetMonitorInfoW(MonitorFromWindow(hwnd, 2), &mut monitor) != 0
    };
    let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
    if border != 0 {
        flags |= SWP_FRAMECHANGED;
    }
    if fits_work_area {
        let work = monitor.work;
        width = width.min(work.right - work.left);
        height = height.min(work.bottom - work.top);
        position.left = position.left.clamp(work.left, work.right - width);
        position.top = position.top.clamp(work.top, work.bottom - height);
    } else {
        flags |= SWP_NOMOVE;
    }
    unsafe {
        SetWindowPos(
            hwnd,
            null_mut(),
            position.left,
            position.top,
            width,
            height,
            flags,
        )
    };
}

pub(super) fn show_extra(context: *mut c_void, id: u64, spec: &WindowSpec) -> Result<(), String> {
    let hwnd = create_window(context, id, spec, WindowMode::Popover)?;
    unsafe {
        ShowWindow(hwnd, 5);
        SetForegroundWindow(hwnd);
        UpdateWindow(hwnd);
    }
    Ok(())
}

pub(super) fn focus(id: u64) {
    with_window(id, |window| unsafe {
        if IsIconic(window) != 0 {
            ShowWindow(window, 9);
        }
        SetForegroundWindow(window);
    });
}

pub(super) fn toggle_maximized(id: u64) {
    with_window(id, |window| unsafe {
        let data = GetWindowLongPtrW(window, USERDATA) as *const Window;
        if data
            .as_ref()
            .is_some_and(|window| window.fullscreen_on_maximize)
        {
            toggle_window_fullscreen(window);
        } else {
            ShowWindow(window, if IsZoomed(window) != 0 { 9 } else { 3 });
        }
    });
}

pub(super) fn is_maximized(id: u64) -> bool {
    let window = handle(id);
    !window.is_null() && unsafe { IsZoomed(window) != 0 }
}

pub(super) fn minimize(id: u64) {
    with_window(id, |window| unsafe {
        ShowWindow(window, 6);
    });
}
pub(super) fn quit() {
    unsafe {
        PostQuitMessage(0);
    }
}

pub(super) fn close(id: u64) {
    with_window(id, |window| unsafe {
        DestroyWindow(window);
    });
}
pub(super) fn invalidate(id: u64) {
    with_window(id, |window| unsafe {
        InvalidateRect(window, null(), 0);
    });
}

pub(super) fn toggle_fullscreen(id: u64) {
    with_window(id, toggle_window_fullscreen);
}

fn monitor_screen(monitor: Handle) -> Option<WinRect> {
    let mut info = Monitor {
        size: std::mem::size_of::<Monitor>() as u32,
        screen: WinRect::default(),
        work: WinRect::default(),
        flags: 0,
    };
    (unsafe { GetMonitorInfoW(monitor, &mut info) } != 0).then_some(info.screen)
}

fn set_window_rect(hwnd: Handle, rect: WinRect, flags: u32) -> bool {
    unsafe {
        SetWindowPos(
            hwnd,
            null_mut(), // HWND_TOP when z-order is updated
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            flags,
        ) != 0
    }
}

fn restore_window_frame(hwnd: Handle, window: &Window, style: isize, placement: &Placement) {
    if window.supports_corner_preference.get() {
        set_corner_preference(hwnd, window.mode.corner_preference(false));
    }
    unsafe {
        SetWindowLongPtrW(hwnd, STYLE, style);
        SetWindowPlacement(hwnd, placement);
        SetWindowPos(hwnd, null_mut(), 0, 0, 0, 0, 0x0027);
    }
}

fn toggle_window_fullscreen(hwnd: Handle) {
    let window = unsafe { (GetWindowLongPtrW(hwnd, USERDATA) as *const Window).as_ref() };
    let Some(window) = window.filter(|window| window.mode.is_top_level()) else {
        return;
    };
    let (context, id) = (window.context, window.id);
    if let Some((style, placement)) = window.fullscreen.take() {
        restore_window_frame(hwnd, window, style, &placement);
        notify_placement(context, id);
        return;
    }
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let Some(screen) = monitor_screen(monitor) else {
        notify_placement(context, id);
        return;
    };
    let mut placement: Placement = unsafe { std::mem::zeroed() };
    placement.length = std::mem::size_of::<Placement>() as u32;
    if unsafe { GetWindowPlacement(hwnd, &mut placement) } == 0 {
        notify_placement(context, id);
        return;
    }
    let style = unsafe { GetWindowLongPtrW(hwnd, STYLE) };
    if unsafe { IsZoomed(hwnd) } != 0 {
        // Save the zoomed placement first so it can still be restored on exit.
        unsafe { ShowWindow(hwnd, 9) };
    }
    window.fullscreen.set(Some((style, placement)));
    if window.supports_corner_preference.get() {
        set_corner_preference(hwnd, CornerPreference::DoNotRound);
    }
    // The full-size client lets the Shell place the taskbar behind this window
    // while active, with normal Alt+Tab and taskbar behavior when minimized.
    let windowed = unsafe { GetWindowLongPtrW(hwnd, STYLE) };
    let borderless = (windowed & !(OVERLAPPED as isize)) | (WS_POPUP as isize);
    let style_changed = unsafe { SetWindowLongPtrW(hwnd, STYLE, borderless) } != 0;
    if !style_changed || !set_window_rect(hwnd, screen, SWP_FRAMECHANGED | SWP_NOOWNERZORDER) {
        window.fullscreen.take();
        restore_window_frame(hwnd, window, style, &placement);
    }
    notify_placement(context, id);
}

pub(super) fn is_fullscreen(id: u64) -> bool {
    let mut fullscreen = false;
    with_window(id, |hwnd| unsafe {
        let data = GetWindowLongPtrW(hwnd, USERDATA) as *const Window;
        fullscreen = data
            .as_ref()
            .is_some_and(|window| window.fullscreen.get().is_some());
    });
    fullscreen
}

pub(super) fn register_font(path: &Path) -> Result<(), String> {
    let path_wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    (unsafe { AddFontResourceExW(path_wide.as_ptr(), 0x10, null()) } > 0)
        .then_some(())
        .ok_or_else(|| format!("GDI could not register {}", path.display()))
}

pub(super) fn clipboard(text: &str) -> Option<u64> {
    let utf16 = wide(text);
    unsafe {
        if OpenClipboard(GetActiveWindow()) == 0 {
            return None;
        }
        let mut written = false;
        let memory = GlobalAlloc(2, utf16.len() * 2);
        if !memory.is_null() {
            let output = GlobalLock(memory).cast::<u16>();
            if output.is_null() {
                GlobalFree(memory);
            } else {
                std::ptr::copy_nonoverlapping(utf16.as_ptr(), output, utf16.len());
                GlobalUnlock(memory);
                if EmptyClipboard() == 0 || SetClipboardData(13, memory).is_null() {
                    GlobalFree(memory);
                } else {
                    written = true;
                }
            }
        }
        CloseClipboard();
        written.then(clipboard_stamp)
    }
}

pub(super) fn clipboard_stamp() -> u64 {
    unsafe { GetClipboardSequenceNumber().into() }
}

pub(super) fn paste(context: *mut c_void, id: u64, rich: bool) {
    let text = unsafe {
        if OpenClipboard(handle(id)) == 0 {
            return;
        }
        if rich && let Some((code, bytes)) = clipboard_picture() {
            CloseClipboard();
            ffcrate_host_event(
                context,
                id,
                NativeEvent {
                    kind: 13,
                    code,
                    ..Default::default()
                },
                bytes.as_ptr(),
                bytes.len(),
            );
            return;
        }
        let memory = GetClipboardData(13);
        let mut text = String::new();
        if !memory.is_null() {
            let input = GlobalLock(memory).cast::<u16>();
            if !input.is_null() {
                let units = std::slice::from_raw_parts(input, GlobalSize(memory) / 2);
                text = String::from_utf16_lossy(
                    &units[..units.iter().position(|c| *c == 0).unwrap_or(units.len())],
                );
                GlobalUnlock(memory);
            }
        }
        CloseClipboard();
        text
    };
    send(
        context,
        id,
        NativeEvent {
            kind: 12,
            ..Default::default()
        },
        &text,
    );
}

fn clipboard_picture() -> Option<(u32, Vec<u8>)> {
    let png = unsafe { RegisterClipboardFormatW(wide("PNG").as_ptr()) };
    if png != 0
        && let Some(data) = clipboard_bytes(png)
        && data.starts_with(b"\x89PNG\r\n\x1a\n")
    {
        return Some((1, data));
    }
    for format in [17, 8] {
        if let Some(bitmap) = clipboard_bytes(format).and_then(dib_to_bmp) {
            return Some((3, bitmap));
        }
    }
    None
}

fn clipboard_bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let memory = GetClipboardData(format);
        if memory.is_null() {
            return None;
        }
        let length = GlobalSize(memory);
        if length == 0 || length > 64 * 1024 * 1024 {
            return None;
        }
        let input = GlobalLock(memory).cast::<u8>();
        if input.is_null() {
            return None;
        }
        let output = std::slice::from_raw_parts(input, length).to_vec();
        GlobalUnlock(memory);
        Some(output)
    }
}

fn dib_to_bmp(data: Vec<u8>) -> Option<Vec<u8>> {
    let dword = |offset: usize| {
        data.get(offset..offset + 4)
            .and_then(|bytes| bytes.try_into().ok())
            .map(u32::from_le_bytes)
    };
    let header = dword(0)? as usize;
    if header < 40 || header > data.len() {
        return None;
    }
    let bit_count = u16::from_le_bytes(data.get(14..16)?.try_into().ok()?);
    let compression = dword(16)?;
    let colors = dword(32)? as usize;
    let palette = if colors == 0 && bit_count <= 8 {
        1usize << bit_count
    } else {
        colors
    };
    let masks = match (header, compression) {
        (40, 3) => 12,
        (40, 6) => 16,
        _ => 0,
    };
    let start = header
        .checked_add(masks)?
        .checked_add(palette.checked_mul(4)?)?;
    if start >= data.len() {
        return None;
    }
    let mut bitmap = Vec::with_capacity(14 + data.len());
    bitmap.extend_from_slice(b"BM");
    bitmap.extend_from_slice(&((14 + data.len()) as u32).to_le_bytes());
    bitmap.extend_from_slice(&[0; 4]);
    bitmap.extend_from_slice(&((14 + start) as u32).to_le_bytes());
    bitmap.extend(data);
    Some(bitmap)
}

fn point(lparam: isize) -> WinPoint {
    WinPoint {
        x: (lparam as u16 as i16).into(),
        y: ((lparam >> 16) as u16 as i16).into(),
    }
}

fn client_point(window: Handle, lparam: isize) -> WinPoint {
    let mut at = point(lparam);
    unsafe { ScreenToClient(window, &mut at) };
    at
}

fn notify_placement(context: *mut c_void, id: u64) {
    send(
        context,
        id,
        NativeEvent {
            kind: WINDOW_PLACEMENT_CHANGED,
            ..Default::default()
        },
        "",
    );
}

fn refresh_cursor(context: *mut c_void, id: u64, window: Handle, check_hit: bool) -> bool {
    unsafe {
        let mut at = WinPoint::default();
        if GetCursorPos(&mut at) == 0 {
            return false;
        }
        if check_hit {
            if WindowFromPoint(at) != window {
                return false;
            }
            let screen = (at.x & 0xffff) | (at.y << 16);
            if SendMessageW(window, WM_NCHITTEST, 0, screen as isize) != HTCLIENT {
                return false;
            }
        }
        if ScreenToClient(window, &mut at) == 0 {
            return false;
        }
        let scale = GetDpiForWindow(window).max(96) as f32 / 96.0;
        let position = Point::new(at.x as f32 / scale, at.y as f32 / scale);
        let resource = match host_cursor(context, id, position) {
            Cursor::Auto | Cursor::Default => 32512,
            Cursor::Text => 32513,
            Cursor::Crosshair => 32515,
            Cursor::ResizeHorizontal => 32644,
            Cursor::ResizeVertical => 32645,
            Cursor::Move | Cursor::Grabbing => 32646,
            Cursor::NotAllowed => 32648,
            Cursor::Pointer | Cursor::Grab => 32649,
        };
        let cursor = LoadCursorW(null_mut(), core::ptr::without_provenance(resource));
        if cursor.is_null() {
            return false;
        }
        SetCursor(cursor);
        true
    }
}

fn keycode(virtual_key: usize) -> u32 {
    match virtual_key {
        9 => 1,
        13 => 2,
        27 => 3,
        32 => 4,
        37 => 5,
        39 => 6,
        38 => 7,
        40 => 8,
        36 => 9,
        35 => 10,
        8 => 11,
        46 => 12,
        65 => 13,
        67 => 14,
        86 => 15,
        88 => 16,
        122 => 17,
        90 => 18,
        89 => 19,
        33 => 20,
        34 => 21,
        123 => 22,
        _ => 0,
    }
}

unsafe extern "system" fn window_proc(
    hwnd: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == 0x0081 {
        unsafe {
            let creation = &*(lparam as *const Create);
            let &(context, id, mode, fullscreen_on_maximize) =
                &*creation
                    .parameter
                    .cast::<(*mut c_void, u64, WindowMode, bool)>();
            let data = Box::new(Window {
                context,
                id,
                fullscreen: Cell::new(None),
                fullscreen_on_maximize,
                maximized: Cell::new(false),
                supports_corner_preference: Cell::new(false),
                hover: Cell::new(false),
                caption_hover: Cell::new(false),
                high_surrogate: Cell::new(None),
                mouse_down: Cell::new(false),
                mode,
            });
            SetWindowLongPtrW(hwnd, USERDATA, Box::into_raw(data) as isize);
            WINDOWS.with(|windows| windows.borrow_mut().insert(id, hwnd));
            if mode != WindowMode::TrayHost {
                files::accept_drops(hwnd);
            }
            return DefWindowProcW(hwnd, message, wparam, lparam);
        }
    }

    let data = unsafe { GetWindowLongPtrW(hwnd, USERDATA) as *mut Window };
    if data.is_null() {
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }
    let (context, id) = unsafe { ((*data).context, (*data).id) };
    if message == 0x001C {
        super::system::windows_lifecycle(wparam != 0);
    }
    let mode = unsafe { (*data).mode };
    if mode == WindowMode::TrayHost && tray::message(context, message, lparam) {
        return 0;
    }
    let event = |kind, code, p: WinPoint, a, b, flags| {
        let scale = (unsafe { GetDpiForWindow(hwnd) }.max(96) as f32) / 96.0;
        send(
            context,
            id,
            NativeEvent {
                kind,
                code,
                x: p.x as f32 / scale,
                y: p.y as f32 / scale,
                a,
                b,
                flags,
            },
            "",
        );
    };
    match message {
        WM_SYSCOMMAND if unsafe { (*data).fullscreen_on_maximize } => {
            let fullscreen = unsafe { (*data).fullscreen.get().is_some() };
            match wparam & 0xfff0 {
                SC_MAXIMIZE => {
                    if !fullscreen {
                        toggle_window_fullscreen(hwnd);
                    }
                    return 0;
                }
                SC_RESTORE if fullscreen && unsafe { IsIconic(hwnd) } == 0 => {
                    toggle_window_fullscreen(hwnd);
                    return 0;
                }
                _ => {}
            }
        }
        0x0233 => {
            if let Some((position, files)) = files::dropped_files(wparam as Handle) {
                let scale = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0;
                let point = Point::new(position.x as f32 / scale, position.y as f32 / scale);
                super::dispatch::native_file_drop(context, id, point, files);
            }
            return 0;
        }
        WM_NCCALCSIZE if mode == WindowMode::Custom => unsafe {
            if (*data).fullscreen.get().is_some() {
                return 0;
            }
            let client = &mut *(lparam as *mut WinRect);
            if IsZoomed(hwnd) != 0 {
                let mut monitor: Monitor = std::mem::zeroed();
                monitor.size = std::mem::size_of::<Monitor>() as u32;
                if GetMonitorInfoW(MonitorFromWindow(hwnd, 2), &mut monitor) != 0 {
                    *client = monitor.work;
                }
            } else if (*data).supports_corner_preference.get()
                && client.right - client.left > 2 * CUSTOM_FRAME_BORDER
                && client.bottom - client.top > 2 * CUSTOM_FRAME_BORDER
            {
                // A physical non-client pixel gives DWM a border to compose around the client.
                client.left += CUSTOM_FRAME_BORDER;
                client.top += CUSTOM_FRAME_BORDER;
                client.right -= CUSTOM_FRAME_BORDER;
                client.bottom -= CUSTOM_FRAME_BORDER;
            }
            return 0;
        },
        WM_NCHITTEST if mode == WindowMode::Custom => unsafe {
            if (*data).fullscreen.get().is_some() {
                return HTCLIENT;
            }
            let at = point(lparam);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let scale = dpi as f32 / 96.0;
            let mut edge = WinRect::default();
            if IsZoomed(hwnd) == 0 && GetWindowRect(hwnd, &mut edge) != 0 {
                let margin = (7.0 * scale).round() as i32;
                let h = if at.x < edge.left + margin {
                    -1
                } else if at.x >= edge.right - margin {
                    1
                } else {
                    0
                };
                let v = if at.y < edge.top + margin {
                    -1
                } else if at.y >= edge.bottom - margin {
                    1
                } else {
                    0
                };
                let resize = match (h, v) {
                    (-1, -1) => 13,
                    (1, -1) => 14,
                    (-1, 1) => 16,
                    (1, 1) => 17,
                    (-1, _) => 10,
                    (1, _) => 11,
                    (_, -1) => 12,
                    (_, 1) => 15,
                    _ => 0,
                };
                if resize != 0 {
                    return resize;
                }
            }
            let at = client_point(hwnd, lparam);
            let at = Point::new(at.x as f32 / scale, at.y as f32 / scale);
            // Windows 11 uses this non-client hit test to show Snap Layouts.
            return match host_window_hit(context, id, at) {
                Some((_, Some(WindowControl::ToggleMaximized))) => HTMAXBUTTON,
                Some((true, _)) => HTCAPTION,
                _ => HTCLIENT,
            };
        },
        WM_NCMOUSEMOVE | WM_NCMOUSELEAVE if mode == WindowMode::Custom => {
            let over_maximize = message == WM_NCMOUSEMOVE && wparam == HTMAXBUTTON as usize;
            let was_over_maximize = unsafe { (*data).caption_hover.replace(over_maximize) };
            if over_maximize {
                if !was_over_maximize {
                    let mut track = TrackMouse {
                        size: std::mem::size_of::<TrackMouse>() as u32,
                        flags: 0x12, // TME_NONCLIENT | TME_LEAVE
                        window: hwnd,
                        hover_time: 0,
                    };
                    unsafe { TrackMouseEvent(&mut track) };
                }
                event(2, u32::MAX, client_point(hwnd, lparam), 0.0, 0.0, 0);
            } else if was_over_maximize {
                event(2, u32::MAX, WinPoint { x: -1, y: -1 }, 0.0, 0.0, 0);
            }
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK
            if mode == WindowMode::Custom && wparam == HTMAXBUTTON as usize =>
        {
            // Route a click to the rendered button. Capture delivers its release as WM_LBUTTONUP.
            unsafe {
                if GetMessageExtraInfo() as u32 & 0xffff_ff00 == 0xff51_5700 {
                    return 0;
                }
                (*data).mouse_down.set(true);
                SetCapture(hwnd);
            }
            event(1, u32::MAX, client_point(hwnd, lparam), 0.0, 0.0, 0);
            return 0;
        }
        0x0006 if mode == WindowMode::Popover && wparam as u16 == 0 => unsafe {
            PostMessageW(hwnd, 0x0010, 0, 0);
        },
        0x0002 => {
            accessibility::close(hwnd);
            camera::release_window(id);
            #[cfg(any(feature = "audio", feature = "video"))]
            media::release_window(id);
            #[cfg(feature = "webview2")]
            webview2::close(id);
        }
        0x0082 => unsafe {
            SetWindowLongPtrW(hwnd, USERDATA, 0);
            drop(Box::from_raw(data));
            send(
                context,
                id,
                NativeEvent {
                    kind: 9,
                    ..Default::default()
                },
                "",
            );
            let last = WINDOWS.with(|windows| {
                let mut windows = windows.borrow_mut();
                windows.remove(&id);
                windows.is_empty()
            });
            if last {
                PostQuitMessage(0);
            }
            return DefWindowProcW(hwnd, message, wparam, lparam);
        },
        0x0014 => return 1,
        0x003d if lparam as i32 == -25 => return accessibility::get_object(hwnd, wparam, lparam),
        accessibility::MESSAGE => {
            accessibility::deliver(context, id, hwnd);
            return 0;
        }
        #[cfg(any(feature = "audio", feature = "video"))]
        media::MEDIA_CHANGED => {
            media::changed(id);
            return 0;
        }
        #[cfg(any(feature = "audio", feature = "video"))]
        media::MEDIA_COMMAND => {
            media::transport_command(id);
            return 0;
        }
        #[cfg(any(feature = "audio", feature = "video"))]
        media::EXIT_FULLSCREEN => {
            media::exit(id, lparam as Handle);
            return 0;
        }
        #[cfg(feature = "webview2")]
        webview2::MESSAGE => {
            webview2::deliver_messages(context, id);
            return 0;
        }
        WM_SETCURSOR if lparam & 0xffff == HTCLIENT => {
            if refresh_cursor(context, id, hwnd, false) {
                return 1;
            }
        }
        0x000F => {
            paint(context, id, hwnd);
            refresh_cursor(context, id, hwnd, true);
            return 0;
        }
        0x007e => unsafe {
            DISPLAYS.with_borrow_mut(BTreeMap::clear);
            if (*data).fullscreen.get().is_some()
                && IsIconic(hwnd) == 0
                && let Some(screen) =
                    monitor_screen(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST))
            {
                set_window_rect(hwnd, screen, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            InvalidateRect(hwnd, null(), 0);
        },
        0x0003 | 0x0005 => unsafe {
            #[cfg(feature = "webview2")]
            webview2::parent_position_changed(id);
            if message == 0x0005 && mode.is_top_level() {
                let maximized = IsZoomed(hwnd) != 0;
                if (*data).maximized.replace(maximized) != maximized {
                    notify_placement(context, id);
                }
            }
            InvalidateRect(hwnd, null(), 0);
        },
        0x02e0 => {
            let rect = unsafe { *(lparam as *const WinRect) };
            let rect = if unsafe { (*data).fullscreen.get().is_some() } {
                let monitor = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) };
                monitor_screen(monitor).unwrap_or(rect)
            } else {
                rect
            };
            set_window_rect(hwnd, rect, SWP_NOZORDER | SWP_NOACTIVATE);
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return 0;
        }
        0x0200..=0x0202 => unsafe {
            if GetMessageExtraInfo() as u32 & 0xffff_ff00 == 0xff51_5700 {
                return 0;
            }
            let p = point(lparam);
            match message {
                0x0201 => {
                    (*data).mouse_down.set(true);
                    SetCapture(hwnd);
                    event(1, u32::MAX, p, 0.0, 0.0, 0);
                }
                0x0202 => {
                    (*data).mouse_down.set(false);
                    event(3, u32::MAX, p, 0.0, 0.0, 0);
                    ReleaseCapture();
                }
                _ => {
                    if !(*data).hover.replace(true) {
                        let mut track = TrackMouse {
                            size: std::mem::size_of::<TrackMouse>() as u32,
                            flags: 2,
                            window: hwnd,
                            hover_time: 0,
                        };
                        TrackMouseEvent(&mut track);
                    }
                    event(2, u32::MAX, p, 0.0, 0.0, 0);
                }
            }
            return 0;
        },
        0x0205 => {
            event(14, 0, point(lparam), 0.0, 0.0, 0);
            return 0;
        }
        0x02a3 => {
            unsafe {
                (*data).hover.set(false);
            }
            event(22, u32::MAX, WinPoint { x: -1, y: -1 }, 0.0, 0.0, 0);
            return 0;
        }
        0x0215 => {
            if unsafe { (*data).mouse_down.replace(false) } {
                event(4, u32::MAX, WinPoint::default(), 0.0, 0.0, 0);
            }
        }
        0x0241..=0x0243 | 0x0245..=0x0247 | 0x024c
            if message >= 0x0245
                || (mode == WindowMode::Custom && wparam >> 16 == HTMAXBUTTON as usize) =>
        {
            let p = client_point(hwnd, lparam);
            let phase = match message {
                0x0242 | 0x0246 => 1,
                0x0241 | 0x0245 => 2,
                0x0243 | 0x0247 => 3,
                _ => 4,
            };
            event(phase, wparam as u16 as u32, p, 0.0, 0.0, 0);
            return 0;
        }
        0x020a | 0x020e => {
            let mut p = point(lparam);
            unsafe {
                ScreenToClient(hwnd, &mut p);
            }
            let delta = ((wparam >> 16) as u16 as i16) as f32 / 120.0 * 54.0;
            let (dx, dy) = if message == 0x020e {
                (delta, 0.0)
            } else {
                (0.0, -delta)
            };
            const MK_CONTROL: usize = 0x0008;
            let control = u32::from(wparam & MK_CONTROL != 0);
            event(5, 0, p, dx, dy, control);
            return 0;
        }
        0x0100 => {
            let code = keycode(wparam);
            let shift = unsafe { GetKeyState(16) } < 0;
            let shortcut = unsafe { GetKeyState(17) } < 0;
            if code != 0 {
                event(
                    6,
                    code,
                    WinPoint::default(),
                    0.0,
                    0.0,
                    shift as u32 | ((shortcut as u32) << 1),
                );
            }
        }
        0x0102 => {
            let unit = wparam as u16;
            let high = unsafe { (*data).high_surrogate.replace(None) };
            if (0xd800..=0xdbff).contains(&unit) {
                unsafe {
                    (*data).high_surrogate.set(Some(unit));
                }
            } else if unit >= 32 {
                let units = [high.unwrap_or(unit), unit];
                let text = String::from_utf16_lossy(&units[..if high.is_some() { 2 } else { 1 }]);
                send(
                    context,
                    id,
                    NativeEvent {
                        kind: 7,
                        ..Default::default()
                    },
                    &text,
                );
            }
            return 0;
        }
        0x0007 => event(21, 0, WinPoint::default(), 0.0, 0.0, 0),
        0x0008 => event(10, 0, WinPoint::default(), 0.0, 0.0, 0),
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

struct Surface {
    #[cfg(feature = "webview2")]
    window: u64,
    dc: Handle,
    scale: f32,
    pixels: *mut u8,
    stride: usize,
    height: usize,
}

fn display_metrics(hwnd: Handle) -> (WinRect, i32) {
    let monitor = unsafe { MonitorFromWindow(hwnd, 2) };
    DISPLAYS.with_borrow_mut(|displays| {
        if let Some(metrics) = displays.get(&monitor) {
            return *metrics;
        }
        let mut named = NamedMonitor {
            info: Monitor {
                size: size_of::<NamedMonitor>() as u32,
                screen: WinRect::default(),
                work: WinRect::default(),
                flags: 0,
            },
            device: [0; 32],
        };
        if unsafe { GetMonitorInfoW(monitor, &mut named.info) } == 0 {
            return (WinRect::default(), -1);
        }
        let mut mode = DisplayMode {
            size: size_of::<DisplayMode>() as u16,
            ..Default::default()
        };
        const CURRENT_SETTINGS: u32 = u32::MAX;
        const DISPLAY_ORIENTATION: u32 = 0x0000_0080;
        let read =
            unsafe { EnumDisplaySettingsW(named.device.as_ptr(), CURRENT_SETTINGS, &mut mode) };
        let rotation =
            if read != 0 && mode.fields & DISPLAY_ORIENTATION != 0 && mode.orientation < 4 {
                mode.orientation as i32 * 90
            } else {
                -1
            };
        let metrics = (named.info.screen, rotation);
        displays.insert(monitor, metrics);
        metrics
    })
}

fn paint(context: *mut c_void, id: u64, hwnd: Handle) {
    unsafe {
        let mut state: Paint = std::mem::zeroed();
        let screen = BeginPaint(hwnd, &mut state);
        if screen.is_null() {
            return;
        }
        let mut client = WinRect::default();
        GetClientRect(hwnd, &mut client);
        let width = client.right.max(1);
        let height = client.bottom.max(1);
        let memory = CreateCompatibleDC(screen);
        let mut bits = null_mut();
        let bitmap = if memory.is_null() {
            null_mut()
        } else if i64::from(width) * i64::from(height) <= 16_000_000 {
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
            CreateDIBSection(screen, &info, 0, &mut bits, null_mut(), 0)
        } else {
            CreateCompatibleBitmap(screen, width, height)
        };
        let (dc, previous) = if bitmap.is_null() {
            (screen, null_mut())
        } else {
            (memory, SelectObject(memory, bitmap))
        };
        SetBkMode(dc, 1);
        let brush = CreateSolidBrush(rgb(ffcrate_host_canvas_color(context, id)));
        FillRect(dc, &client, brush);
        DeleteObject(brush);
        let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
        let mut surface = Surface {
            #[cfg(feature = "webview2")]
            window: id,
            dc,
            scale,
            pixels: bits.cast(),
            stride: width as usize * 4,
            height: height as usize,
        };
        let (display, rotation) = display_metrics(hwnd);
        let viewport = NativeViewport {
            scale,
            screen_width: (display.right - display.left) as f32 / scale,
            screen_height: (display.bottom - display.top) as f32 / scale,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            left: 0.0,
            rotation,
            system_top: 0.0,
            system_right: 0.0,
            system_bottom: 0.0,
            system_left: 0.0,
            visible_width: width as f32 / scale,
            visible_height: height as f32 / scale,
            keyboard_inset: 0.0,
        };
        ffcrate_host_paint(
            context,
            id,
            (&mut surface as *mut Surface).cast(),
            width as f32 / scale,
            height as f32 / scale,
            &viewport,
        );
        if !bitmap.is_null() {
            BitBlt(screen, 0, 0, width, height, memory, 0, 0, 0x00cc_0020);
            SelectObject(memory, previous);
            DeleteObject(bitmap);
        }
        if !memory.is_null() {
            DeleteDC(memory);
        }
        EndPaint(hwnd, &state);
        if let Ok(session) = (&*context.cast::<RefCell<Session>>()).try_borrow()
            && let Some(window) = session.windows.get(&id)
        {
            accessibility::publish(hwnd, scale, window.accessibility_ui().accessibility_tree());
            let frames: Vec<_> = window.ui.video_frames().collect();
            drop(session);
            camera::layout(id, scale, &frames);
            #[cfg(feature = "video")]
            media::layout(id, scale, &frames);
        }
        #[cfg(feature = "webview2")]
        webview2::commit(id, hwnd, scale);
    }
}

fn rgb(color: Color) -> u32 {
    u32::from(color.r) | (u32::from(color.g) << 8) | (u32::from(color.b) << 16)
}

pub(super) fn capture_region(id: u64, area: crate::Rect) -> Option<crate::image::Image> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDC(hwnd: Handle) -> Handle;
        fn ReleaseDC(hwnd: Handle, dc: Handle) -> i32;
    }
    let hwnd = handle(id);
    if hwnd.is_null()
        || ![area.x, area.y, area.width, area.height]
            .iter()
            .all(|value| value.is_finite())
    {
        return None;
    }
    unsafe {
        let mut client = WinRect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetClientRect(hwnd, &mut client) == 0 {
            return None;
        }
        let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
        let left = ((area.x * scale).floor() as i32).max(0);
        let top = ((area.y * scale).floor() as i32).max(0);
        let right = (((area.x + area.width) * scale).ceil() as i32).min(client.right);
        let bottom = (((area.y + area.height) * scale).ceil() as i32).min(client.bottom);
        let width = right.checked_sub(left)?;
        let height = bottom.checked_sub(top)?;
        if width <= 0 || height <= 0 || i64::from(width) * i64::from(height) > 16_000_000 {
            return None;
        }
        let screen = GetDC(hwnd);
        if screen.is_null() {
            return None;
        }
        let memory = CreateCompatibleDC(screen);
        let image = if memory.is_null() {
            None
        } else {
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
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(screen, &info, 0, &mut bits, null_mut(), 0);
            let image = if bitmap.is_null() || bits.is_null() {
                None
            } else {
                let previous = SelectObject(memory, bitmap);
                let copied = BitBlt(memory, 0, 0, width, height, screen, left, top, 0x00cc0020);
                GdiFlush();
                let pixels = (copied != 0).then(|| {
                    std::slice::from_raw_parts(
                        bits.cast::<u8>(),
                        width as usize * height as usize * 4,
                    )
                    .to_vec()
                });
                SelectObject(memory, previous);
                pixels.map(|mut pixels| {
                    for pixel in pixels.chunks_exact_mut(4) {
                        pixel.swap(0, 2);
                        pixel[3] = 255;
                    }
                    pixels
                })
            };
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            DeleteDC(memory);
            image
        };
        ReleaseDC(hwnd, screen);
        crate::image::Image::rgba(width as u32, height as u32, image?).ok()
    }
}

pub(super) struct NativeCanvas {
    #[cfg(feature = "webview2")]
    window: u64,
    dc: Handle,
    scale: f32,
    pixels: *mut u8,
    stride: usize,
    height: usize,
}

pub(super) fn measure_content_height(window: u64, node: &crate::Node, width: f32) -> Option<f32> {
    let dc = unsafe { CreateCompatibleDC(null_mut()) };
    if dc.is_null() {
        return None;
    }
    let dpi = unsafe { GetDpiForWindow(handle(window)) }.max(96);
    let mut canvas = NativeCanvas {
        #[cfg(feature = "webview2")]
        window,
        dc,
        scale: dpi as f32 / 96.0,
        pixels: null_mut(),
        stride: 0,
        height: 0,
    };
    let height = crate::Ui::measure_content_height(node, width, &mut canvas);
    unsafe { DeleteDC(dc) };
    Some(height)
}
impl NativeCanvas {
    pub(super) fn new(handle: *mut c_void) -> Self {
        let surface = unsafe { &*handle.cast::<Surface>() };
        Self {
            #[cfg(feature = "webview2")]
            window: surface.window,
            dc: surface.dc,
            scale: surface.scale,
            pixels: surface.pixels,
            stride: surface.stride,
            height: surface.height,
        }
    }
    fn pixel(&self, length: f32) -> i32 {
        (length * self.scale).round() as i32
    }
    fn rect(&self, area: Rect) -> WinRect {
        WinRect {
            left: self.pixel(area.x),
            top: self.pixel(area.y),
            right: self.pixel(area.x + area.width),
            bottom: self.pixel(area.y + area.height),
        }
    }
    fn font(&self, name: &str, size: f32, traits: FontTraits) -> Handle {
        let face = wide(if traits.monospace {
            "Consolas"
        } else if name.is_empty() {
            "Segoe UI"
        } else {
            name
        });
        unsafe {
            CreateFontW(
                -self.pixel(size).max(1),
                0,
                0,
                0,
                if traits.bold { 600 } else { 400 },
                u32::from(traits.italic),
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                face.as_ptr(),
            )
        }
    }

    fn paint_brush(&self, color: Color, draw: impl FnOnce(Handle, Handle) -> bool) -> bool {
        let argb = u32::from_be_bytes([color.a, color.r, color.g, color.b]);
        self.paint_with_brush(
            |brush| unsafe { GdipCreateSolidFill(argb, brush) == 0 },
            draw,
        )
    }

    fn paint_with_brush(
        &self,
        create: impl FnOnce(*mut Handle) -> bool,
        draw: impl FnOnce(Handle, Handle) -> bool,
    ) -> bool {
        let mut graphics = null_mut();
        unsafe {
            if GdipCreateFromHDC(self.dc, &mut graphics) != 0 {
                return false;
            }
            let mut brush = null_mut();
            let drawn = if create(&mut brush) {
                GdipSetSmoothingMode(graphics, 4);
                let drawn = draw(graphics, brush);
                GdipDeleteBrush(brush);
                drawn
            } else {
                false
            };
            GdipDeleteGraphics(graphics);
            drawn
        }
    }

    fn gradient_fill(
        &mut self,
        area: Rect,
        radius: f32,
        gradient: crate::GradientPaint<'_>,
    ) -> bool {
        if !area.visible() || gradient.opacity <= 0.0 {
            return true;
        }
        let direction = gradient.end.delta(gradient.start);
        let squared = direction.x * direction.x + direction.y * direction.y;
        if !(2..=128).contains(&gradient.stops.len()) || squared < f32::EPSILON {
            return false;
        }
        let (width, height) = (area.width * self.scale, area.height * self.scale);
        let (x, y) = (area.x * self.scale, area.y * self.scale);
        let origin = Point::new(x + gradient.start.x * width, y + gradient.start.y * height);
        // Transform the gradient's normal to device coordinates, keeping stop
        // positions consistent with the unit square used by the other renderers.
        let normal = Point::new(direction.x / width, direction.y / height);
        let factor = squared / (normal.x * normal.x + normal.y * normal.y);
        let base = -(gradient.start.x * direction.x + gradient.start.y * direction.y);
        let low = ((base + direction.x.min(0.0) + direction.y.min(0.0)) / squared).min(0.0);
        let high = ((base + direction.x.max(0.0) + direction.y.max(0.0)) / squared).max(1.0);
        let endpoint = |t: f32| {
            Point::new(
                origin.x + normal.x * factor * t,
                origin.y + normal.y * factor * t,
            )
        };
        let (start, end) = (endpoint(low), endpoint(high));
        let argb = |color: Color| {
            let alpha = (f32::from(color.a) * gradient.opacity).round() as u8;
            u32::from_be_bytes([alpha, color.r, color.g, color.b])
        };
        let mut colors = [0; 130];
        let mut positions = [0.0; 130];
        let mut count = 0;
        if gradient.stops[0].offset > low {
            colors[0] = argb(gradient.stops[0].color);
            count += 1;
        }
        for stop in gradient.stops {
            colors[count] = argb(stop.color);
            positions[count] = (stop.offset - low) / (high - low);
            count += 1;
        }
        if positions[count - 1] < 1.0 {
            colors[count] = colors[count - 1];
            positions[count] = 1.0;
            count += 1;
        }
        self.push_rounded_clip(area, radius);
        let drawn = self.paint_with_brush(
            |brush| unsafe {
                const TILE_FLIP_BOTH_AXES: i32 = 3;
                if GdipCreateLineBrush(
                    &start,
                    &end,
                    colors[0],
                    colors[count - 1],
                    TILE_FLIP_BOTH_AXES,
                    brush,
                ) != 0
                {
                    return false;
                }
                if count > 2
                    && GdipSetLinePresetBlend(
                        *brush,
                        colors.as_ptr(),
                        positions.as_ptr(),
                        count as i32,
                    ) != 0
                {
                    GdipDeleteBrush(*brush);
                    return false;
                }
                true
            },
            |graphics, brush| unsafe {
                GdipFillRectangle(graphics, brush, x, y, width, height) == 0
            },
        );
        self.pop_clip();
        drawn
    }

    fn antialiased_fill(&self, rect: WinRect, color: Color, radius: f32) -> bool {
        let (x, y, w, h) = (
            rect.left as f32,
            rect.top as f32,
            (rect.right - rect.left) as f32,
            (rect.bottom - rect.top) as f32,
        );
        let diameter = (radius * self.scale * 2.0).clamp(0.0, w.min(h));
        self.paint_brush(color, |graphics, brush| unsafe {
            // With PixelOffsetModeHalf, integer edges fall between pixels.
            GdipSetPixelOffsetMode(graphics, 4);
            if diameter == 0.0 {
                return GdipFillRectangle(graphics, brush, x, y, w, h) == 0;
            }
            let mut path = null_mut();
            if GdipCreatePath(0, &mut path) != 0 {
                return false;
            }
            let right = x + w - diameter;
            let bottom = y + h - diameter;
            let rounded = [
                (right, y, -90.0),
                (right, bottom, 0.0),
                (x, bottom, 90.0),
                (x, y, 180.0),
            ]
            .into_iter()
            .all(|(left, top, start)| {
                GdipAddPathArc(path, left, top, diameter, diameter, start, 90.0) == 0
            }) && GdipClosePathFigure(path) == 0;
            let drawn = rounded && GdipFillPath(graphics, brush, path) == 0;
            GdipDeletePath(path);
            drawn
        })
    }

    /// The selected GDI font is also the source of the translucent text font.
    fn translucent_text(&self, point: Point, text: &[u16], color: Color) -> bool {
        let mut font = null_mut();
        let mut format = null_mut();
        let at = Rect::new(
            self.pixel(point.x) as f32,
            self.pixel(point.y) as f32,
            0.0,
            0.0,
        );
        unsafe {
            if GdipCreateFontFromDC(self.dc, &mut font) != 0 {
                return false;
            }
            let drawn = if GdipStringFormatGetGenericTypographic(&mut format) == 0 {
                let drawn = self.paint_brush(color, |graphics, brush| {
                    GdipSetTextRenderingHint(graphics, 3); // TextRenderingHintAntiAliasGridFit
                    GdipDrawString(
                        graphics,
                        text.as_ptr(),
                        text.len() as i32,
                        font,
                        &at,
                        format,
                        brush,
                    ) == 0
                });
                GdipDeleteStringFormat(format);
                drawn
            } else {
                false
            };
            GdipDeleteFont(font);
            drawn
        }
    }
}

impl NativeCanvas {
    fn paint_backdrop(&mut self, area: Rect, radius: f32, corners: f32, tint: Color, fade: bool) {
        if self.pixels.is_null() {
            self.fill(area, tint, corners);
            return;
        }
        let scaled = self.rect(area);
        let mut clip = WinRect::default();
        unsafe {
            GdiFlush();
            if GetClipBox(self.dc, &mut clip) <= 1 {
                return;
            }
            let rect = |r: WinRect| {
                Rect::new(
                    r.left as f32,
                    r.top as f32,
                    (r.right - r.left) as f32,
                    (r.bottom - r.top) as f32,
                )
            };
            blur::apply(
                std::slice::from_raw_parts_mut(self.pixels, self.stride * self.height),
                self.stride,
                self.height,
                blur::Backdrop {
                    area: rect(scaled),
                    clip: rect(clip),
                    radius: radius * self.scale,
                    corners: corners * self.scale,
                    tint,
                    fade,
                },
            );
        }
    }
}

impl Canvas for NativeCanvas {
    #[cfg(feature = "webview2")]
    fn web_view_ready(&self, key: u64, view: &crate::webview::WebView) -> bool {
        webview2::ready(self.window, key, view)
    }
    fn linear_gradient(&mut self, rect: Rect, radius: f32, gradient: crate::GradientPaint<'_>) {
        if !self.gradient_fill(rect, radius, gradient) {
            crate::render::paint::gradient::paint(self, rect, radius, gradient);
        }
    }

    fn push_transform(&mut self, mut transform: Affine) -> bool {
        transform.tx *= self.scale;
        transform.ty *= self.scale;
        unsafe {
            let state = SaveDC(self.dc);
            if state == 0 {
                return false;
            }
            if SetGraphicsMode(self.dc, 2) != 0 && ModifyWorldTransform(self.dc, &transform, 2) != 0
            {
                true
            } else {
                RestoreDC(self.dc, state);
                false
            }
        }
    }
    fn pop_transform(&mut self) {
        self.pop_clip();
    }
    fn set_text_direction(&mut self, right_to_left: bool) {
        const TA_RTLREADING: u32 = 256;
        // The paint DC uses the default left-edge, top-edge reference point.
        unsafe {
            SetTextAlign(self.dc, if right_to_left { TA_RTLREADING } else { 0 });
        }
    }

    fn backdrop_blur(&mut self, area: Rect, radius: f32, corners: f32, tint: Color) {
        self.paint_backdrop(area, radius, corners, tint, false);
    }
    fn backdrop_blur_fade(&mut self, area: Rect, radius: f32, corners: f32) {
        self.paint_backdrop(area, radius, corners, Color::rgba(0, 0, 0, 0), true);
    }
    fn fill(&mut self, area: Rect, color: Color, radius: f32) {
        if color.a == 0 || !area.visible() {
            return;
        }
        let rect = self.rect(area);
        if rect.right <= rect.left || rect.bottom <= rect.top {
            return;
        }
        if (color.a < 255 || radius > 0.0) && self.antialiased_fill(rect, color, radius) {
            return;
        }
        unsafe {
            let brush = CreateSolidBrush(rgb(color));
            if radius <= 0.0 {
                FillRect(self.dc, &rect, brush);
            } else {
                let old_brush = SelectObject(self.dc, brush);
                let old_pen = SelectObject(self.dc, GetStockObject(8));
                let d = self.pixel(radius * 2.0);
                RoundRect(self.dc, rect.left, rect.top, rect.right, rect.bottom, d, d);
                SelectObject(self.dc, old_pen);
                SelectObject(self.dc, old_brush);
            }
            DeleteObject(brush);
        }
    }

    fn text(&mut self, point: Point, text: &str, name: &str, size: f32, bold: bool, color: Color) {
        self.styled_text(
            point,
            text,
            name,
            size,
            FontTraits {
                bold,
                ..Default::default()
            },
            color,
        );
    }

    fn styled_text(
        &mut self,
        point: Point,
        text: &str,
        name: &str,
        size: f32,
        traits: FontTraits,
        color: Color,
    ) {
        if text.is_empty() || color.a == 0 {
            return;
        }
        let font = self.font(name, size, traits);
        let wide: Vec<_> = text.encode_utf16().collect();
        unsafe {
            let previous = SelectObject(self.dc, font);
            if color.a == 255 || !self.translucent_text(point, &wide, color) {
                SetTextColor(self.dc, rgb(color));
                TextOutW(
                    self.dc,
                    self.pixel(point.x),
                    self.pixel(point.y),
                    wide.as_ptr(),
                    wide.len() as i32,
                );
            }
            SelectObject(self.dc, previous);
            DeleteObject(font);
        }
    }

    fn measure_text(&mut self, text: &str, name: &str, size: f32, bold: bool) -> f32 {
        self.measure_styled_text(
            text,
            name,
            size,
            FontTraits {
                bold,
                ..Default::default()
            },
        )
    }

    fn measure_styled_text(
        &mut self,
        text: &str,
        name: &str,
        size: f32,
        traits: FontTraits,
    ) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let font = self.font(name, size, traits);
        let wide: Vec<_> = text.encode_utf16().collect();
        let mut measured = WinSize {
            width: 0,
            height: 0,
        };
        unsafe {
            let previous = SelectObject(self.dc, font);
            GetTextExtentPoint32W(self.dc, wide.as_ptr(), wide.len() as i32, &mut measured);
            SelectObject(self.dc, previous);
            DeleteObject(font);
        }
        measured.width as f32 / self.scale
    }

    fn glyph(&mut self, frame: Rect, code: char, name: &str, size: f32, color: Color) {
        if color.a == 0 {
            return;
        }
        let center = Point::new(frame.x + frame.width / 2.0, frame.y + frame.height / 2.0);
        let mut utf16 = [0; 2];
        let wide = code.encode_utf16(&mut utf16);
        let drawn = if color.a == 255
            && let [unit] = *wide
        {
            let font = self.font(name, size, FontTraits::default());
            let mut ink = GlyphMetrics::default();
            let identity = [1 << 16, 0, 0, 1 << 16];
            unsafe {
                let selected = SelectObject(self.dc, font);
                let found = GetGlyphOutlineW(
                    self.dc,
                    u32::from(unit),
                    0,
                    &mut ink,
                    0,
                    null_mut(),
                    &identity,
                ) != u32::MAX;
                if found {
                    let alignment = SetTextAlign(self.dc, 24); // TA_LEFT | TA_BASELINE
                    SetTextColor(self.dc, rgb(color));
                    let x = self.pixel(center.x) - ink.origin.x - ink.width as i32 / 2;
                    let y = self.pixel(center.y) + ink.origin.y - ink.height as i32 / 2;
                    TextOutW(self.dc, x, y, &unit, 1);
                    SetTextAlign(self.dc, alignment);
                }
                SelectObject(self.dc, selected);
                DeleteObject(font);
                found
            }
        } else {
            false
        };
        if !drawn {
            let mut utf8 = [0; 4];
            let glyph = code.encode_utf8(&mut utf8);
            let width = self.measure_text(glyph, name, size, false);
            let origin = Point::new(center.x - width / 2.0, center.y - size / 2.0);
            self.text(origin, glyph, name, size, false, color);
        }
    }

    fn image_size(&mut self, path: &str) -> Option<Size> {
        let mut temporary = None;
        let image = image_handle(path, &mut temporary);
        let (width, height) = bitmap_dimensions(image)?;
        Some(Size::new(width as f32, height as f32))
    }

    fn image(&mut self, area: Rect, path: &str, fit: ImageFit) {
        self.cropped_image(area, path, fit, ImageCrop::FULL);
    }

    fn cropped_image(&mut self, area: Rect, path: &str, fit: ImageFit, crop: ImageCrop) {
        self.image_opacity(area, path, fit, crop, 1.0);
    }

    fn image_opacity(
        &mut self,
        area: Rect,
        path: &str,
        fit: ImageFit,
        crop: ImageCrop,
        opacity: f32,
    ) {
        let mut temporary = None;
        let image = image_handle(path, &mut temporary);
        let Some((w, h)) = bitmap_dimensions(image) else {
            return;
        };
        unsafe {
            let crop = ImageCrop::new(crop.x, crop.y, crop.width, crop.height);
            let left = (w as f32 * crop.x) as i32;
            let top = (h as f32 * crop.y) as i32;
            let source_width = (w as f32 * crop.width)
                .round()
                .max(1.0)
                .min((w as i32 - left) as f32) as i32;
            let source_height = (h as f32 * crop.height)
                .round()
                .max(1.0)
                .min((h as i32 - top) as f32) as i32;
            let target = fit.bounds(area, Size::new(source_width as f32, source_height as f32));
            let mut graphics = null_mut();
            self.push_clip(area);
            if GdipCreateFromHDC(self.dc, &mut graphics) == 0 {
                let mut attributes = null_mut();
                if opacity < 1.0 && GdipCreateImageAttributes(&mut attributes) == 0 {
                    let mut matrix = [0.0_f32; 25];
                    for index in [0, 6, 12, 24] {
                        matrix[index] = 1.0;
                    }
                    matrix[18] = opacity;
                    GdipSetImageAttributesColorMatrix(attributes, 1, 1, matrix.as_ptr(), null(), 0);
                }
                GdipDrawImageRectRectI(
                    graphics,
                    image,
                    self.pixel(target.x),
                    self.pixel(target.y),
                    self.pixel(target.width),
                    self.pixel(target.height),
                    left,
                    top,
                    source_width,
                    source_height,
                    2,
                    attributes,
                    null_mut(),
                    null_mut(),
                );
                if !attributes.is_null() {
                    GdipDisposeImageAttributes(attributes);
                }
                GdipDeleteGraphics(graphics);
            }
            self.pop_clip();
        }
    }

    fn push_clip(&mut self, area: Rect) {
        let rect = self.rect(area);
        unsafe {
            SaveDC(self.dc);
            IntersectClipRect(self.dc, rect.left, rect.top, rect.right, rect.bottom);
        }
    }
    fn push_rounded_clip(&mut self, area: Rect, radius: f32) {
        self.push_clip(area);
        if radius <= 0.0 {
            return;
        }
        let r = self.rect(area);
        let diameter = self.pixel(radius * 2.0);
        unsafe {
            let region =
                CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, diameter, diameter);
            if !region.is_null() {
                ExtSelectClipRgn(self.dc, region, 1);
                DeleteObject(region);
            }
        }
    }
    fn ellipse(&mut self, area: Rect, color: Color) {
        let r = self.rect(area);
        self.paint_brush(color, |graphics, brush| unsafe {
            GdipFillEllipseI(
                graphics,
                brush,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
            ) == 0
        });
    }
    fn stroke_path(&mut self, points: &[Point], width: f32, color: Color) {
        let Ok(count) = i32::try_from(points.len()) else {
            return;
        };
        if count < 2 || width <= 0.0 {
            return;
        }
        let points: Vec<_> = points
            .iter()
            .map(|point| Point::new(point.x * self.scale, point.y * self.scale))
            .collect();
        let argb = u32::from_be_bytes([color.a, color.r, color.g, color.b]);
        unsafe {
            let mut graphics = null_mut();
            if GdipCreateFromHDC(self.dc, &mut graphics) != 0 {
                return;
            }
            let mut pen = null_mut();
            if GdipCreatePen1(argb, width * self.scale, 2, &mut pen) == 0 {
                GdipSetSmoothingMode(graphics, 4);
                GdipSetPenStartCap(pen, 2);
                GdipSetPenEndCap(pen, 2);
                GdipSetPenLineJoin(pen, 2);
                GdipDrawLines(graphics, pen, points.as_ptr(), count);
                GdipDeletePen(pen);
            }
            GdipDeleteGraphics(graphics);
        }
    }
    fn fill_polygon(&mut self, points: &[Point], color: Color) {
        let Ok(count) = i32::try_from(points.len()) else {
            return;
        };
        if count < 3 || color.a == 0 {
            return;
        }
        let points: Vec<_> = points
            .iter()
            .map(|point| Point::new(point.x * self.scale, point.y * self.scale))
            .collect();
        self.paint_brush(color, |graphics, brush| unsafe {
            GdipFillPolygon(graphics, brush, points.as_ptr(), count, 0) == 0
        });
    }
    fn pop_clip(&mut self) {
        unsafe {
            RestoreDC(self.dc, -1);
        }
    }
}
