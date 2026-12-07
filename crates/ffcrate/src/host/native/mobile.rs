use std::{
    borrow::Cow,
    ffi::c_void,
    path::{Path, PathBuf},
};

use crate::{
    Affine, Canvas, Color, DeepLinks, DeviceOrientation, FileDialog, FontTraits, ImageCrop,
    ImageFit, Point, Rect, Size, WindowSpec,
};

use super::{
    MenuBarExtra, NativeEvent, Session, apply_effects, document_result, ffcrate_host_event,
};
use std::cell::RefCell;

#[path = "mobile_background.rs"]
pub mod background;

#[repr(C)]
#[derive(Clone, Copy)]
struct Text {
    data: *const u16,
    len: usize,
}

impl Text {
    fn new(value: &[u16]) -> Self {
        Self {
            data: value.as_ptr(),
            len: value.len(),
        }
    }
}

fn with_text<T>(text: &str, call: impl FnOnce(Text) -> T) -> T {
    const SHORT_TEXT: usize = 128;
    // UTF-16 never uses more code units than the original UTF-8 byte count.
    if text.len() <= SHORT_TEXT {
        let mut units = [0; SHORT_TEXT];
        let mut length = 0;
        for unit in text.encode_utf16() {
            units[length] = unit;
            length += 1;
        }
        return call(Text::new(&units[..length]));
    }
    call(Text::new(&text.encode_utf16().collect::<Vec<_>>()))
}

fn with_texts<T>(texts: &[String], call: impl FnOnce(*const Text, usize) -> T) -> T {
    let storage: Vec<Vec<u16>> = texts
        .iter()
        .map(|text| text.encode_utf16().collect())
        .collect();
    let values: Vec<_> = storage.iter().map(|value| Text::new(value)).collect();
    call(values.as_ptr(), values.len())
}

unsafe extern "C" {
    fn ff_mobile_choose_photos(id: u64, action: u64, kind: u8, limit: u32) -> bool;
    #[cfg(feature = "cache")]
    fn ff_mobile_image_budget(item: u64, total: u64, epoch: u64);
    #[cfg(target_os = "ios")]
    fn ff_mobile_run(context: *mut c_void, id: u64, title: Text, full: bool, monitor: bool) -> i32;
    #[cfg(all(target_os = "ios", feature = "mobile"))]
    fn ff_mobile_apple_home(sink: *mut c_void, receive: extern "C" fn(*mut c_void, Text));
    #[cfg(all(target_os = "ios", feature = "mobile"))]
    fn ff_mobile_raster_image(path: Text, output: *mut u8, side: usize) -> bool;
    #[cfg(target_os = "android")]
    fn ff_mobile_jni(vm: *mut c_void) -> i32;
    #[cfg(target_os = "android")]
    fn ff_mobile_service(
        service: i32,
        source: *const u8,
        len: usize,
        sink: *mut c_void,
        receive: extern "C" fn(*mut c_void, *const u8, usize),
    ) -> bool;
    fn ff_mobile_window(id: u64, operation: u32, title: Text, full: bool);
    fn ff_mobile_browser(url: Text) -> bool;
    fn ff_mobile_reduced_motion() -> bool;
    fn ff_mobile_orientation() -> u8;
    #[cfg(all(target_os = "ios", debug_assertions))]
    fn ff_mobile_resident() -> usize;
    fn ff_mobile_font(path: Text) -> bool;
    fn ff_mobile_copy(value: Text) -> u64;
    fn ff_mobile_clipboard_stamp() -> u64;
    fn ff_mobile_paste(id: u64, rich: bool);
    fn ff_mobile_choose(
        id: u64,
        action: u64,
        title: Text,
        types: *const Text,
        len: usize,
        multi: bool,
    ) -> bool;
    fn ff_mobile_export(id: u64, action: u64, paths: *const Text, len: usize) -> bool;
    fn ff_mobile_fill(canvas: *mut c_void, rect: Rect, color: Color, radius: f32, ellipse: bool);
    #[cfg(target_os = "ios")]
    fn ff_mobile_linear_gradient(
        canvas: *mut c_void,
        rect: Rect,
        radius: f32,
        start: Point,
        end: Point,
        stops: *const crate::GradientStop,
        count: usize,
        opacity: f32,
    ) -> bool;
    fn ff_mobile_text(
        canvas: *mut c_void,
        at: Point,
        text: Text,
        font: Text,
        size: f32,
        traits: u32,
        color: Color,
        frame: Rect,
    );
    fn ff_mobile_measure(
        canvas: *mut c_void,
        text: Text,
        font: Text,
        size: f32,
        traits: u32,
    ) -> f32;
    fn ff_mobile_image_size(path: Text) -> Size;
    fn ff_mobile_image(
        canvas: *mut c_void,
        rect: Rect,
        path: Text,
        fit: u32,
        crop: ImageCrop,
        opacity: f32,
    );
    #[cfg(target_os = "ios")]
    fn ff_mobile_raster(rect: Rect, pixels: *const u8, len: usize, width: u32, height: u32);
    fn ff_mobile_clip(canvas: *mut c_void, rect: Rect, radius: f32);
    fn ff_mobile_scale(canvas: *mut c_void, anchor: Point, x: f32, y: f32);
    fn ff_mobile_transform(canvas: *mut c_void, transform: Affine);
    fn ff_mobile_restore(canvas: *mut c_void);
    fn ff_mobile_stroke(
        canvas: *mut c_void,
        points: *const Point,
        count: usize,
        width: f32,
        color: Color,
    );
    fn ff_mobile_blur(canvas: *mut c_void, rect: Rect, radius: f32, corners: f32, tint: Color);
}

fn image_path(path: &str) -> Option<Cow<'_, str>> {
    #[cfg(feature = "cache")]
    {
        let resource = crate::assets::images::resolve(path)?;
        let limits = crate::assets::images::decoded_limits();
        unsafe {
            ff_mobile_image_budget(
                limits.max_item_bytes.unwrap_or(u64::MAX),
                limits.max_total_bytes.unwrap_or(u64::MAX),
                crate::assets::images::decoded_epoch(),
            )
        };
        Some(resource)
    }
    #[cfg(not(feature = "cache"))]
    {
        Some(Cow::Borrowed(path))
    }
}

#[cfg(target_os = "ios")]
pub(super) fn run(
    context: *mut c_void,
    first: Option<(u64, &WindowSpec)>,
    _: Option<&MenuBarExtra>,
    _: Option<&DeepLinks>,
    monitor: bool,
) -> Result<(), String> {
    let (id, spec) = first.ok_or("iOS requires a foreground root window")?;
    let status = with_text(&spec.title, |title| unsafe {
        ff_mobile_run(context, id, title, spec.fullscreen, monitor)
    });
    (status == 0)
        .then_some(())
        .ok_or_else(|| format!("UIApplicationMain returned {status}"))
}

#[cfg(target_os = "android")]
pub(super) fn run(
    _: *mut c_void,
    _: Option<(u64, &WindowSpec)>,
    _: Option<&MenuBarExtra>,
    _: Option<&DeepLinks>,
    _: bool,
) -> Result<(), String> {
    Err("Android Applications attach to an Activity with Application::attach_android".into())
}

fn command(id: u64, action: u32) {
    unsafe { ff_mobile_window(id, action, Text::new(&[]), false) };
}

pub(super) fn open(_: *mut c_void, id: u64, spec: &WindowSpec) -> Result<(), String> {
    with_text(&spec.title, |title| unsafe {
        ff_mobile_window(id, 0, title, spec.fullscreen)
    });
    Ok(())
}

pub(super) fn show_extra(context: *mut c_void, id: u64, spec: &WindowSpec) -> Result<(), String> {
    open(context, id, spec)
}

pub(super) fn focus(id: u64) {
    command(id, 1);
}
pub(super) fn close(id: u64) {
    command(id, 2);
}
pub(super) fn invalidate(id: u64) {
    command(id, 3);
}
#[cfg(all(debug_assertions, feature = "agent"))]
pub(super) fn agent_keyboard(id: u64, show: bool) {
    command(id, if show { 7 } else { 8 });
}
pub(super) fn toggle_fullscreen(id: u64) {
    command(id, 4);
}
pub(super) fn toggle_maximized(id: u64) {
    toggle_fullscreen(id);
}
pub(super) fn minimize(id: u64) {
    command(id, 5);
}
pub(super) fn quit() {
    command(0, 6);
}

pub(super) fn open_browser(url: &str) -> Result<(), String> {
    with_text(url, |url| unsafe { ff_mobile_browser(url) })
        .then_some(())
        .ok_or("could not open the system browser".into())
}

pub(super) fn reduced_motion() -> bool {
    unsafe { ff_mobile_reduced_motion() }
}

pub(super) fn device_orientation() -> DeviceOrientation {
    DeviceOrientation::from_code(unsafe { ff_mobile_orientation() })
}

#[cfg(all(target_os = "ios", debug_assertions))]
pub(super) fn resident_bytes() -> Option<usize> {
    let value = unsafe { ff_mobile_resident() };
    (value > 0).then_some(value)
}

#[cfg(all(target_os = "android", debug_assertions))]
pub(super) fn resident_bytes() -> Option<usize> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let resident = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?;
    resident
        .split_ascii_whitespace()
        .next()?
        .parse::<usize>()
        .ok()?
        .checked_mul(1024)
}

pub(super) fn register_font(path: &Path) -> Result<(), String> {
    with_text(&path.to_string_lossy(), |path| unsafe {
        ff_mobile_font(path)
    })
    .then_some(())
    .ok_or_else(|| format!("could not register font {}", path.display()))
}

pub(super) fn clipboard(value: &str) -> Option<u64> {
    let stamp = with_text(value, |value| unsafe { ff_mobile_copy(value) });
    (stamp != 0).then_some(stamp)
}

pub(super) fn clipboard_stamp() -> u64 {
    unsafe { ff_mobile_clipboard_stamp() }
}

pub(super) fn paste(_: *mut c_void, id: u64, rich: bool) {
    unsafe { ff_mobile_paste(id, rich) };
}

pub(super) fn cache_dir() -> PathBuf {
    #[cfg(target_os = "ios")]
    return std::env::temp_dir();
    #[cfg(target_os = "android")]
    ANDROID_DIRS
        .get()
        .map(|(_, cache)| cache.clone())
        .unwrap_or_default()
}

/// The application sandbox paths. Android publishes them before calling its scene factory.
#[cfg(feature = "mobile")]
pub fn paths() -> std::io::Result<ffcrate_files::Paths> {
    use ffcrate_files::Directory;
    #[cfg(target_os = "ios")]
    let paths = {
        extern "C" fn receive(sink: *mut c_void, value: Text) {
            let path = unsafe { &mut *sink.cast::<PathBuf>() };
            *path = PathBuf::from(read_text(value.data, value.len));
        }
        let mut home = PathBuf::new();
        unsafe { ff_mobile_apple_home((&mut home as *mut PathBuf).cast(), receive) };
        let support = home.join("Library");
        ffcrate_files::Paths {
            documents: Directory::new(home.join("Documents")),
            data: Directory::new(support.join("Application Support")),
            cache: Directory::new(support.join("Caches")),
            temporary: Directory::new(cache_dir()),
        }
    };
    #[cfg(target_os = "android")]
    let paths = {
        let (files, cache) = ANDROID_DIRS.get().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotConnected,
                "the Android host has not attached",
            )
        })?;
        ffcrate_files::Paths {
            documents: Directory::new(files.join("documents")),
            data: Directory::new(files.join("data")),
            cache: Directory::new(cache),
            temporary: Directory::new(cache.join("tmp")),
        }
    };
    for directory in [
        &paths.documents,
        &paths.data,
        &paths.cache,
        &paths.temporary,
    ] {
        std::fs::create_dir_all(directory.path())?;
    }
    Ok(paths)
}

/// Decode bitmap artwork into a centered RGBA square with transparent margins.
#[cfg(feature = "mobile")]
pub fn rasterize_square(path: &Path, side: usize) -> Result<Vec<[u8; 4]>, String> {
    if !(1..=1024).contains(&side) {
        return Err("invalid bitmap size".into());
    }
    let mut pixels = vec![[0; 4]; side * side];
    #[cfg(target_os = "ios")]
    let decoded = with_text(&path.to_string_lossy(), |path| unsafe {
        ff_mobile_raster_image(path, pixels.as_mut_ptr().cast(), side)
    });
    #[cfg(target_os = "android")]
    let decoded = {
        use ffcrate_android_bridge as bridge;
        let mut request = Vec::new();
        bridge::string(&mut request, path.to_str().ok_or("invalid bitmap path")?);
        request.extend_from_slice(&(side as u32).to_be_bytes());
        let result = bridge::call(2, &request)?;
        let channels = result[1..].as_chunks::<4>();
        if channels.0.len() != pixels.len() || !channels.1.is_empty() {
            return Err("Android returned an invalid image".into());
        }
        pixels.copy_from_slice(channels.0);
        true
    };
    decoded
        .then_some(pixels)
        .ok_or("unsupported or invalid bitmap artwork".into())
}

pub(super) fn choose_files(
    id: u64,
    action: u64,
    dialog: &FileDialog,
) -> Result<Vec<String>, String> {
    if let Some(name) = &dialog.save_name {
        let name = Path::new(name).file_name().ok_or("invalid document name")?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let directory = cache_dir().join(format!("ffcrate-export-{stamp}"));
        std::fs::create_dir(&directory).map_err(|error| error.to_string())?;
        return Ok(vec![directory.join(name).to_string_lossy().into_owned()]);
    }
    let shown = with_text(&dialog.title, |title| {
        with_texts(&dialog.extensions, |extensions, len| unsafe {
            ff_mobile_choose(id, action, title, extensions, len, dialog.multiple)
        })
    });
    shown
        .then(Vec::new)
        .ok_or("a document picker is already active or unavailable".into())
}

pub(super) fn choose_photos(
    id: u64,
    action: u64,
    picker: &crate::PhotoPicker,
) -> Result<(), String> {
    unsafe { ff_mobile_choose_photos(id, action, picker.kind as u8, picker.limit) }
        .then_some(())
        .ok_or_else(|| "photo picker is already active or unavailable".into())
}

pub(super) fn export_documents(id: u64, action: u64, paths: &[String]) -> Result<(), String> {
    if paths.is_empty() || paths.iter().any(|path| !Path::new(path).is_file()) {
        return Err("export requires existing local files".into());
    }
    with_texts(paths, |files, len| unsafe {
        ff_mobile_export(id, action, files, len)
    })
    .then_some(())
    .ok_or("could not open the system export picker".into())
}

fn read_text(data: *const u16, len: usize) -> String {
    if data.is_null() || len == 0 {
        String::new()
    } else {
        // Both platform callers supply valid UTF-16 storage for this callback.
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(data, len) })
    }
}

#[unsafe(no_mangle)]
extern "C" fn ffcrate_mobile_event_utf16(
    context: *mut c_void,
    id: u64,
    event: NativeEvent,
    value: Text,
) {
    let text = read_text(value.data, value.len);
    unsafe { ffcrate_host_event(context, id, event, text.as_ptr(), text.len()) };
}

#[unsafe(no_mangle)]
extern "C" fn ffcrate_mobile_document_result(
    context: *mut c_void,
    id: u64,
    action: u64,
    value: Text,
    failure: bool,
) {
    let result = std::panic::catch_unwind(|| {
        let host = unsafe { &*context.cast::<RefCell<Session>>() };
        let text = read_text(value.data, value.len);
        let result = if failure {
            Err(text)
        } else {
            Ok(text
                .split('\0')
                .filter(|path| !path.is_empty())
                .map(str::to_owned)
                .collect())
        };
        let effects = document_result(host, id, action, result);
        apply_effects(context, host, effects);
    });
    if let Err(_error) = result {
        eprintln!("FFCrate: document callback panicked");
        #[cfg(debug_assertions)]
        unsafe {
            super::diagnostics::panicked(context, id, "Document callback panicked", &_error);
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn ffcrate_mobile_ime(context: *mut c_void, id: u64) -> u32 {
    let host = unsafe { &*context.cast::<RefCell<Session>>() };
    host.try_borrow()
        .ok()
        .and_then(|host| host.windows.get(&id).map(|window| window.ui.mobile_input()))
        .unwrap_or(0)
}

#[cfg(target_os = "android")]
static ANDROID_DIRS: std::sync::OnceLock<(PathBuf, PathBuf)> = std::sync::OnceLock::new();

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "C" fn ffcrate_android_directories(assets: Text, cache: Text) {
    let assets = PathBuf::from(read_text(assets.data, assets.len));
    let cache = PathBuf::from(read_text(cache.data, cache.len));
    if let Some(files) = assets.parent() {
        let _ = ANDROID_DIRS.set((files.into(), cache));
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
unsafe extern "C" fn ffcrate_android_scan_barcode(
    data: *const u8,
    len: usize,
    width: i32,
    height: i32,
    formats: *const std::ffi::c_char,
    context: *mut c_void,
    deliver: extern "C" fn(*mut c_void, *const std::ffi::c_char),
) {
    use crate::{
        media::{BarcodeFormat, Luma, scan_luma},
        system::{Reply, Status},
    };
    if data.is_null()
        || formats.is_null()
        || !(24..=4096).contains(&width)
        || !(24..=4096).contains(&height)
        || len != width as usize * height as usize
        || len > 4_194_304
    {
        return;
    }
    let formats = unsafe { std::ffi::CStr::from_ptr(formats) }
        .to_str()
        .unwrap_or("invalid");
    let selected = formats
        .split(',')
        .filter_map(|format| match format {
            "qr_code" => Some(BarcodeFormat::Qr),
            "ean_8" => Some(BarcodeFormat::Ean8),
            "ean_13" => Some(BarcodeFormat::Ean13),
            "upc_a" => Some(BarcodeFormat::UpcA),
            _ => None,
        })
        .collect::<Vec<_>>();
    let reply = if !formats.is_empty() && selected.is_empty() {
        Reply::error(
            Status::Unsupported,
            "Android camera supports QR, EAN-8, EAN-13 and UPC-A",
        )
    } else {
        let pixels = unsafe { std::slice::from_raw_parts(data, len) };
        let frame = Luma::new(width as usize, height as usize, width as usize, pixels).unwrap();
        let fields = scan_luma(frame, &selected)
            .into_iter()
            .take(16)
            .flat_map(|code| {
                [
                    code.format.name().into(),
                    code.value.chars().take(4096).collect(),
                ]
            })
            .collect();
        Reply::ready(fields)
    };
    let packet = std::ffi::CString::new(reply.encode()).expect("ASCII system reply");
    deliver(context, packet.as_ptr());
}

#[cfg(target_os = "android")]
type AndroidEntry = fn(&Path, &Path) -> Result<super::AndroidSession, String>;
#[cfg(target_os = "android")]
static ANDROID_ENTRY: std::sync::OnceLock<AndroidEntry> = std::sync::OnceLock::new();

/// Register the Activity bridge from the shared library's JNI_OnLoad.
/// The callback receives the extracted asset directory and writable cache directory.
///
/// # Safety
/// vm must be the live JavaVM supplied by Android to JNI_OnLoad.
#[cfg(target_os = "android")]
pub unsafe fn register_android(vm: *mut c_void, entry: AndroidEntry) -> i32 {
    if ANDROID_ENTRY.set(entry).is_err() {
        return -1;
    }
    let version = unsafe { ff_mobile_jni(vm) };
    if version >= 0 {
        ffcrate_android_bridge::register(android_service);
    }
    version
}

#[cfg(target_os = "android")]
pub(super) fn android_service(service: i32, data: &[u8]) -> Result<Vec<u8>, String> {
    extern "C" fn receive(target: *mut c_void, bytes: *const u8, length: usize) {
        let target = unsafe { &mut *target.cast::<Vec<u8>>() };
        if length != 0 {
            target.extend_from_slice(unsafe { std::slice::from_raw_parts(bytes, length) });
        }
    }
    let mut result = Vec::new();
    let sink = (&mut result as *mut Vec<u8>).cast();
    unsafe { ff_mobile_service(service, data.as_ptr(), data.len(), sink, receive) }
        .then_some(result)
        .ok_or("the Android framework service failed".into())
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "C" fn ffcrate_android_create(assets: Text, cache: Text) -> *mut super::AndroidSession {
    let Some(entry) = ANDROID_ENTRY.get() else {
        return std::ptr::null_mut();
    };
    ffcrate_android_directories(assets, cache);
    let assets = PathBuf::from(read_text(assets.data, assets.len));
    let cache = PathBuf::from(read_text(cache.data, cache.len));
    match std::panic::catch_unwind(|| entry(&assets, &cache)) {
        Ok(Ok(session)) => Box::into_raw(Box::new(session)),
        Ok(Err(error)) => {
            eprintln!("FFCrate: {error}");
            std::ptr::null_mut()
        }
        Err(_) => std::ptr::null_mut(),
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "C" fn ffcrate_android_context(session: &super::AndroidSession) -> *mut c_void {
    (&session.host as *const RefCell<Session>).cast_mut().cast()
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "C" fn ffcrate_android_first(session: &super::AndroidSession) -> u64 {
    session.first
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "C" fn ffcrate_android_fullscreen(session: &super::AndroidSession) -> bool {
    session.fullscreen
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "C" fn ffcrate_android_destroy(session: *mut super::AndroidSession) {
    if !session.is_null() {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
            drop(Box::from_raw(session));
        }));
    }
}

pub(super) struct NativeCanvas(*mut c_void);

impl NativeCanvas {
    pub(super) fn new(handle: *mut c_void) -> Self {
        Self(handle)
    }
}

fn font_flags(traits: FontTraits) -> u32 {
    u32::from(traits.bold) | (u32::from(traits.italic) << 1) | (u32::from(traits.monospace) << 2)
}

impl Canvas for NativeCanvas {
    #[cfg(all(feature = "webview", target_os = "ios"))]
    fn embeds_web(&self) -> bool {
        true
    }
    #[cfg(all(feature = "webview", target_os = "android"))]
    fn embeds_web(&self) -> bool {
        unsafe extern "C" {
            fn ff_mobile_web_available() -> bool;
        }
        unsafe { ff_mobile_web_available() }
    }
    #[cfg(target_os = "ios")]
    fn linear_gradient(&mut self, rect: Rect, radius: f32, gradient: crate::GradientPaint<'_>) {
        if !unsafe {
            ff_mobile_linear_gradient(
                self.0,
                rect,
                radius,
                gradient.start,
                gradient.end,
                gradient.stops.as_ptr(),
                gradient.stops.len(),
                gradient.opacity,
            )
        } {
            crate::render::paint::gradient::paint(self, rect, radius, gradient);
        }
    }

    fn fill(&mut self, rect: Rect, color: Color, radius: f32) {
        unsafe { ff_mobile_fill(self.0, rect, color, radius, false) };
    }
    fn ellipse(&mut self, rect: Rect, color: Color) {
        unsafe { ff_mobile_fill(self.0, rect, color, 0.0, true) };
    }
    fn text(&mut self, at: Point, text: &str, font: &str, size: f32, bold: bool, color: Color) {
        self.styled_text(
            at,
            text,
            font,
            size,
            FontTraits {
                bold,
                ..Default::default()
            },
            color,
        );
    }
    fn measure_text(&mut self, text: &str, font: &str, size: f32, bold: bool) -> f32 {
        self.measure_styled_text(
            text,
            font,
            size,
            FontTraits {
                bold,
                ..Default::default()
            },
        )
    }
    fn styled_text(
        &mut self,
        at: Point,
        text: &str,
        font: &str,
        size: f32,
        traits: FontTraits,
        color: Color,
    ) {
        with_text(text, |text| {
            with_text(font, |font| unsafe {
                ff_mobile_text(
                    self.0,
                    at,
                    text,
                    font,
                    size,
                    font_flags(traits),
                    color,
                    Rect::default(),
                );
            })
        });
    }
    fn measure_styled_text(
        &mut self,
        text: &str,
        font: &str,
        size: f32,
        traits: FontTraits,
    ) -> f32 {
        with_text(text, |text| {
            with_text(font, |font| unsafe {
                ff_mobile_measure(self.0, text, font, size, font_flags(traits))
            })
        })
    }
    fn glyph(&mut self, frame: Rect, code: char, font: &str, size: f32, color: Color) {
        let mut units = [0; 2];
        let glyph = Text::new(code.encode_utf16(&mut units));
        with_text(font, |font| unsafe {
            ff_mobile_text(
                self.0,
                Point::new(frame.x, frame.y),
                glyph,
                font,
                size,
                0,
                color,
                frame,
            );
        });
    }
    fn image_size(&mut self, path: &str) -> Option<Size> {
        let path = image_path(path)?;
        let size = with_text(&path, |path| unsafe { ff_mobile_image_size(path) });
        (size.width > 0.0 && size.height > 0.0).then_some(size)
    }
    fn image(&mut self, rect: Rect, path: &str, fit: ImageFit) {
        self.image_opacity(rect, path, fit, ImageCrop::FULL, 1.0);
    }
    #[cfg(target_os = "ios")]
    fn raster(&mut self, rect: Rect, image: &ffcrate_image::Image) {
        if rect.visible() {
            let pixels = image.pixels();
            unsafe {
                ff_mobile_raster(
                    rect,
                    pixels.as_ptr(),
                    pixels.len(),
                    image.width(),
                    image.height(),
                );
            }
        }
    }
    fn cropped_image(&mut self, rect: Rect, path: &str, fit: ImageFit, crop: ImageCrop) {
        self.image_opacity(rect, path, fit, crop, 1.0);
    }
    fn image_opacity(
        &mut self,
        rect: Rect,
        path: &str,
        fit: ImageFit,
        crop: ImageCrop,
        opacity: f32,
    ) {
        let crop = ImageCrop::new(crop.x, crop.y, crop.width, crop.height);
        let clipped = matches!(fit, ImageFit::None | ImageFit::ScaleDown);
        let target = if clipped {
            let Some(size) = self.image_size(path) else {
                return;
            };
            fit.bounds(
                rect,
                Size::new(size.width * crop.width, size.height * crop.height),
            )
        } else {
            rect
        };
        let Some(path) = image_path(path) else {
            return;
        };
        let fit = match fit {
            ImageFit::Contain => 0,
            ImageFit::Cover => 1,
            ImageFit::Stretch | ImageFit::None | ImageFit::ScaleDown => 2,
        };
        if clipped {
            self.push_clip(rect);
        }
        with_text(&path, |path| unsafe {
            ff_mobile_image(self.0, target, path, fit, crop, opacity)
        });
        if clipped {
            self.pop_clip();
        }
    }
    fn backdrop_blur(&mut self, rect: Rect, radius: f32, corners: f32, tint: Color) {
        unsafe { ff_mobile_blur(self.0, rect, radius, corners, tint) };
    }
    fn push_clip(&mut self, rect: Rect) {
        self.push_rounded_clip(rect, 0.0);
    }
    fn push_rounded_clip(&mut self, rect: Rect, radius: f32) {
        unsafe { ff_mobile_clip(self.0, rect, radius) };
    }
    fn push_scale(&mut self, anchor: Point, x: f32, y: f32) {
        unsafe { ff_mobile_scale(self.0, anchor, x, y) };
    }
    fn pop_scale(&mut self) {
        self.pop_clip();
    }
    fn push_transform(&mut self, transform: Affine) -> bool {
        unsafe { ff_mobile_transform(self.0, transform) };
        true
    }
    fn pop_transform(&mut self) {
        self.pop_clip();
    }
    fn pop_clip(&mut self) {
        unsafe { ff_mobile_restore(self.0) };
    }
    fn stroke_path(&mut self, points: &[Point], width: f32, color: Color) {
        if width.is_finite() && width > 0.0 {
            unsafe { ff_mobile_stroke(self.0, points.as_ptr(), points.len(), width, color) };
        }
    }
    fn fill_polygon(&mut self, points: &[Point], color: Color) {
        unsafe { ff_mobile_stroke(self.0, points.as_ptr(), points.len(), 0.0, color) };
    }
}
