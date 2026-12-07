use std::{
    borrow::Cow,
    cell::RefCell,
    ffi::c_void,
    hash::{DefaultHasher, Hash, Hasher},
    os::unix::ffi::OsStrExt,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};

use super::MenuBarExtra;
use crate::{
    Affine, Canvas, Color, FileDialog, FontTraits, ImageCrop, ImageFit, Point, Rect, Size,
    WindowSpec,
};

#[repr(C)]
struct Status {
    text: *const u8,
    len: usize,
    icon: *const u8,
    icon_len: usize,
}

unsafe extern "C" {
    fn ff_mac_run(
        ctx: *mut c_void,
        id: u64,
        title: *const u8,
        len: usize,
        width: u32,
        height: u32,
        full: bool,
        custom: bool,
        extra: *const Status,
        monitor_frames: bool,
    ) -> bool;
    fn ff_mac_open(
        ctx: *mut c_void,
        id: u64,
        title: *const u8,
        len: usize,
        width: u32,
        height: u32,
        full: bool,
        custom: bool,
    ) -> bool;
    fn ff_mac_close(id: u64);
    fn ff_mac_invalidate(id: u64);
    fn ff_mac_fullscreen(id: u64);
    fn ff_mac_is_fullscreen(id: u64) -> bool;
    fn ff_mac_focus(id: u64);
    fn ff_mac_zoom(id: u64);
    fn ff_mac_reduced_motion() -> bool;
    fn ff_mac_open_browser(url: *const u8, len: usize) -> bool;
    fn ff_mac_open_file(path: *const u8, len: usize) -> bool;
    fn ff_mac_application_icon(path: *const u8, len: usize) -> bool;
    #[cfg(debug_assertions)]
    fn ff_mac_resident_bytes() -> usize;
    fn ff_mac_minimize(id: u64);
    fn ff_mac_quit();
    fn ff_mac_extra(ctx: *mut c_void, id: u64, width: u32, height: u32) -> bool;
    fn ff_mac_backdrop(
        raster: *mut c_void,
        rect: Rect,
        radius: f32,
        corners: f32,
        tint: Color,
        fade: bool,
    );
    fn ff_mac_font(path: *const u8, len: usize) -> bool;
    fn ff_mac_copy(bytes: *const u8, len: usize) -> i64;
    fn ff_mac_clipboard_stamp() -> u64;
    #[cfg(feature = "cache")]
    fn ff_mac_image_budget(item: u64, total: u64, epoch: u64);
    fn ff_mac_paste(ctx: *mut c_void, window: u64, rich: bool);
    fn ff_mac_overlay_raster(raster: *mut c_void, rect: Rect, color: Color) -> bool;
    fn ff_mac_fill(rect: Rect, color: Color, radius: f32);
    fn ff_mac_linear_gradient(
        rect: Rect,
        radius: f32,
        start: Point,
        end: Point,
        stops: *const crate::GradientStop,
        count: usize,
        opacity: f32,
    ) -> bool;
    fn ff_mac_stroke_path(points: *const Point, count: usize, width: f32, color: Color);
    fn ff_mac_transform(transform: Affine);
    fn ff_mac_text(
        at: Point,
        text: *const u8,
        len: usize,
        font: *const u8,
        font_len: usize,
        size: f32,
        traits: u8,
        right_to_left: bool,
        color: Color,
    );
    fn ff_mac_measure(
        text: *const u8,
        len: usize,
        font: *const u8,
        font_len: usize,
        size: f32,
        traits: u8,
    ) -> f32;
    fn ff_mac_glyph(
        rect: Rect,
        text: *const u8,
        len: usize,
        font: *const u8,
        font_len: usize,
        size: f32,
        color: Color,
    );
    fn ff_mac_image_size(path: *const u8, len: usize) -> Size;
    fn ff_mac_image(
        rect: Rect,
        path: *const u8,
        len: usize,
        fit: u32,
        crop: ImageCrop,
        opacity: f32,
    );
    fn ff_mac_raster(rect: Rect, pixels: *const u8, len: usize, width: u32, height: u32);
    fn ff_mac_clip(rect: Rect);
    fn ff_mac_round_clip(rect: Rect, radius: f32);
    fn ff_mac_choose_files(
        title: *const u8,
        title_len: usize,
        extensions: *const u8,
        extensions_len: usize,
        suggested: *const u8,
        suggested_len: usize,
        save: bool,
        multiple: bool,
        result: *mut c_void,
        push: unsafe extern "C" fn(*mut c_void, *const u8, usize),
    );
    fn ff_mac_choose_directory(
        title: *const u8,
        title_len: usize,
        initial: *const u8,
        initial_len: usize,
        result: *mut c_void,
        push: unsafe extern "C" fn(*mut c_void, *const u8, usize),
    );
    fn ff_mac_unclip();
}

fn image_path(path: &str) -> Option<Cow<'_, str>> {
    #[cfg(feature = "cache")]
    {
        let resource = crate::assets::images::resolve(path)?;
        let limits = crate::assets::images::decoded_limits();
        unsafe {
            ff_mac_image_budget(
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

pub(super) fn run(
    ctx: *mut c_void,
    first: Option<(u64, &WindowSpec)>,
    extra: Option<&MenuBarExtra>,
    _: Option<&crate::DeepLinks>,
    monitor_frames: bool,
) -> Result<(), String> {
    let status = extra.map(|extra| {
        let icon = extra
            .icon
            .as_deref()
            .map_or(&[][..], |path| path.as_os_str().as_bytes());
        Status {
            text: extra.title.as_ptr(),
            len: extra.title.len(),
            icon: icon.as_ptr(),
            icon_len: icon.len(),
        }
    });
    let fallback = WindowSpec::new("", "", 0, 0);
    let (id, spec) = first.unwrap_or((0, &fallback));
    let ok = unsafe {
        ff_mac_run(
            ctx,
            id,
            spec.title.as_ptr(),
            spec.title.len(),
            spec.width,
            spec.height,
            spec.fullscreen,
            spec.custom_chrome,
            status.as_ref().map_or(std::ptr::null(), std::ptr::from_ref),
            monitor_frames,
        )
    };
    ok.then_some(())
        .ok_or_else(|| "AppKit could not start the first window".to_owned())
}

pub(super) fn open_browser(url: &str) -> Result<(), String> {
    unsafe { ff_mac_open_browser(url.as_ptr(), url.len()) }
        .then_some(())
        .ok_or_else(|| "AppKit could not open the browser".into())
}

pub(super) fn open_file(path: &Path) -> Result<(), String> {
    let bytes = path.as_os_str().as_bytes();
    unsafe { ff_mac_open_file(bytes.as_ptr(), bytes.len()) }
        .then_some(())
        .ok_or_else(|| "AppKit could not open the file".into())
}

pub(super) fn set_application_icon(path: &Path) -> bool {
    let bytes = path.as_os_str().as_bytes();
    unsafe { ff_mac_application_icon(bytes.as_ptr(), bytes.len()) }
}

pub(super) fn open(ctx: *mut c_void, id: u64, spec: &WindowSpec) -> Result<(), String> {
    let ok = unsafe {
        ff_mac_open(
            ctx,
            id,
            spec.title.as_ptr(),
            spec.title.len(),
            spec.width,
            spec.height,
            spec.fullscreen,
            spec.custom_chrome,
        )
    };
    ok.then_some(())
        .ok_or_else(|| "AppKit could not open the window".to_owned())
}

pub(super) fn close(id: u64) {
    unsafe { ff_mac_close(id) }
}
pub(super) fn invalidate(id: u64) {
    unsafe { ff_mac_invalidate(id) }
}
pub(super) fn toggle_fullscreen(id: u64) {
    unsafe { ff_mac_fullscreen(id) }
}

pub(super) fn is_fullscreen(id: u64) -> bool {
    unsafe { ff_mac_is_fullscreen(id) }
}
pub(super) fn focus(id: u64) {
    unsafe { ff_mac_focus(id) }
}
pub(super) fn toggle_maximized(id: u64) {
    unsafe { ff_mac_zoom(id) }
}

pub(super) fn reduced_motion() -> bool {
    unsafe { ff_mac_reduced_motion() }
}

#[cfg(debug_assertions)]
pub(super) fn resident_bytes() -> Option<usize> {
    let bytes = unsafe { ff_mac_resident_bytes() };
    (bytes != 0).then_some(bytes)
}
pub(super) fn minimize(id: u64) {
    unsafe { ff_mac_minimize(id) }
}
pub(super) fn quit() {
    unsafe { ff_mac_quit() }
}

pub(super) fn show_extra(ctx: *mut c_void, id: u64, spec: &WindowSpec) -> Result<(), String> {
    unsafe { ff_mac_extra(ctx, id, spec.width, spec.height) }
        .then_some(())
        .ok_or_else(|| "AppKit could not show the menu bar popover".into())
}

pub(super) fn register_font(path: &Path) -> Result<(), String> {
    let bytes = path.as_os_str().as_bytes();
    let registered = unsafe { ff_mac_font(bytes.as_ptr(), bytes.len()) };
    FONT_REVISION.fetch_add(1, Ordering::Relaxed);
    registered
        .then_some(())
        .ok_or_else(|| format!("Core Text could not register {}", path.display()))
}

pub(super) fn clipboard(text: &str) -> Option<u64> {
    u64::try_from(unsafe { ff_mac_copy(text.as_ptr(), text.len()) }).ok()
}
pub(super) fn clipboard_stamp() -> u64 {
    unsafe { ff_mac_clipboard_stamp() }
}
pub(super) fn paste(ctx: *mut c_void, id: u64, rich: bool) {
    unsafe { ff_mac_paste(ctx, id, rich) }
}

unsafe extern "C" fn append_path(output: *mut c_void, data: *const u8, length: usize) {
    let bytes = unsafe { std::slice::from_raw_parts(data, length) };
    if let Ok(path) = std::str::from_utf8(bytes) {
        unsafe { &mut *output.cast::<Vec<String>>() }.push(path.into());
    }
}

pub(super) fn choose_files(_: u64, dialog: &FileDialog) -> Result<Vec<String>, String> {
    let mut paths = Vec::new();
    let types = dialog.extensions.join(",");
    let suggested = dialog.save_name.as_deref().unwrap_or("");
    unsafe {
        ff_mac_choose_files(
            dialog.title.as_ptr(),
            dialog.title.len(),
            types.as_ptr(),
            types.len(),
            suggested.as_ptr(),
            suggested.len(),
            dialog.save_name.is_some(),
            dialog.multiple,
            (&raw mut paths).cast(),
            append_path,
        );
    }
    Ok(paths)
}

pub(super) fn choose_directory(
    _: u64,
    title: &str,
    initial: Option<&str>,
) -> Result<Vec<String>, String> {
    let mut paths = Vec::new();
    let initial = initial.unwrap_or_default();
    unsafe {
        ff_mac_choose_directory(
            title.as_ptr(),
            title.len(),
            initial.as_ptr(),
            initial.len(),
            (&raw mut paths).cast(),
            append_path,
        );
    }
    Ok(paths)
}

pub(super) struct NativeCanvas {
    raster: *mut c_void,
    right_to_left: bool,
    state_depth: usize,
    complex_clip: Option<usize>,
}

pub(super) fn measure_content_height(_: u64, node: &crate::Node, width: f32) -> Option<f32> {
    // Text measurement does not need a drawing context.
    let mut canvas = NativeCanvas::new(std::ptr::null_mut());
    Some(crate::Ui::measure_content_height(node, width, &mut canvas))
}

impl NativeCanvas {
    pub(super) fn new(raster: *mut c_void) -> Self {
        Self {
            raster,
            right_to_left: false,
            state_depth: 0,
            complex_clip: None,
        }
    }

    fn push_state(&mut self, complex: bool) {
        self.state_depth += 1;
        if complex && self.complex_clip.is_none() {
            self.complex_clip = Some(self.state_depth);
        }
    }
}

fn font_bits(traits: FontTraits) -> u8 {
    u8::from(traits.bold) | (u8::from(traits.italic) << 1) | (u8::from(traits.monospace) << 2)
}

static FONT_REVISION: AtomicUsize = AtomicUsize::new(0);
const WIDTH_CACHE_SLOTS: usize = 4096;

struct TextWidth {
    text: String,
    family: String,
    size: u32,
    traits: u8,
    width: f32,
}

#[derive(Default)]
struct TextWidths {
    revision: usize,
    slots: Vec<Option<TextWidth>>,
}

thread_local! {
    static TEXT_WIDTHS: RefCell<TextWidths> = RefCell::default();
}

fn text_width(text: &str, family: &str, size: f32, traits: u8) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let measure = || unsafe {
        ff_mac_measure(
            text.as_ptr(),
            text.len(),
            family.as_ptr(),
            family.len(),
            size,
            traits,
        )
    };
    if text.len() + family.len() > 256 {
        return measure();
    }
    let size = size.to_bits();
    let mut hash = DefaultHasher::new();
    (text, family, size, traits).hash(&mut hash);
    let index = hash.finish() as usize % WIDTH_CACHE_SLOTS;
    TEXT_WIDTHS.with_borrow_mut(|cache| {
        let revision = FONT_REVISION.load(Ordering::Relaxed);
        if cache.revision != revision {
            cache.slots.clear();
            cache.revision = revision;
        }
        cache.slots.resize_with(WIDTH_CACHE_SLOTS, || None);
        let slot = &mut cache.slots[index];
        if let Some(entry) = slot
            && entry.size == size
            && entry.traits == traits
            && entry.family == family
            && entry.text == text
        {
            return entry.width;
        }
        // New viewport rows can invalidate layout without changing any of the
        // font metrics. Reuse widths across those frames without an AppKit call.
        let width = measure();
        *slot = Some(TextWidth {
            text: text.into(),
            family: family.into(),
            size,
            traits,
            width,
        });
        width
    })
}

impl Canvas for NativeCanvas {
    #[cfg(feature = "webview")]
    fn embeds_web(&self) -> bool {
        true
    }
    fn linear_gradient(&mut self, rect: Rect, radius: f32, gradient: crate::GradientPaint<'_>) {
        if !unsafe {
            ff_mac_linear_gradient(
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

    fn shade(
        &mut self,
        rect: Rect,
        radius: f32,
        material: crate::shader::Material,
        instance: u64,
        seconds: f32,
        opacity: f32,
    ) -> crate::shader::DrawStatus {
        use crate::shader::DrawStatus;
        if opacity <= 0.0 {
            return DrawStatus::Unavailable;
        }
        // The drawing callback supplies the live Core Graphics context, or the
        // backing raster when this window contains a sampled backdrop.
        let status = unsafe {
            crate::shader::paint_core_graphics(
                self.raster,
                [rect.x, rect.y, rect.width, rect.height],
                radius,
                material,
                instance,
                seconds,
                opacity,
            )
        };
        if matches!(status, DrawStatus::Unavailable | DrawStatus::Pending) {
            crate::render::paint::shader::paint_fallback(self, rect, radius, material, opacity);
        }
        status
    }

    fn set_text_direction(&mut self, right_to_left: bool) {
        self.right_to_left = right_to_left;
    }
    fn push_transform(&mut self, transform: Affine) -> bool {
        self.push_state(transform.b != 0.0 || transform.c != 0.0);
        unsafe { ff_mac_transform(transform) };
        true
    }
    fn pop_transform(&mut self) {
        self.pop_clip();
    }
    fn fill(&mut self, rect: Rect, color: Color, radius: f32) {
        // A uniform full-window overlay can blend directly into the backdrop bitmap.
        // Nonrectangular clips still go through Quartz.
        if radius == 0.0
            && color.a > 0
            && color.a < 255
            && !self.raster.is_null()
            && self.complex_clip.is_none()
            && unsafe { ff_mac_overlay_raster(self.raster, rect, color) }
        {
            return;
        }
        unsafe { ff_mac_fill(rect, color, radius) }
    }
    fn stroke_path(&mut self, points: &[Point], width: f32, color: Color) {
        if width.is_finite() && width > 0.0 {
            unsafe { ff_mac_stroke_path(points.as_ptr(), points.len(), width, color) }
        }
    }
    fn fill_polygon(&mut self, points: &[Point], color: Color) {
        unsafe { ff_mac_stroke_path(points.as_ptr(), points.len(), 0.0, color) }
    }
    fn backdrop_blur(&mut self, rect: Rect, radius: f32, corners: f32, tint: Color) {
        unsafe { ff_mac_backdrop(self.raster, rect, radius, corners, tint, false) }
    }
    fn backdrop_blur_fade(&mut self, rect: Rect, radius: f32, corners: f32) {
        unsafe {
            ff_mac_backdrop(
                self.raster,
                rect,
                radius,
                corners,
                Color::rgba(0, 0, 0, 0),
                true,
            )
        }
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
    fn styled_text(
        &mut self,
        at: Point,
        text: &str,
        font: &str,
        size: f32,
        traits: FontTraits,
        color: Color,
    ) {
        unsafe {
            ff_mac_text(
                at,
                text.as_ptr(),
                text.len(),
                font.as_ptr(),
                font.len(),
                size,
                font_bits(traits),
                self.right_to_left,
                color,
            )
        }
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
    fn measure_styled_text(
        &mut self,
        text: &str,
        font: &str,
        size: f32,
        traits: FontTraits,
    ) -> f32 {
        text_width(text, font, size, font_bits(traits))
    }
    fn glyph(&mut self, rect: Rect, code: char, font: &str, size: f32, color: Color) {
        let mut bytes = [0; 4];
        let glyph = code.encode_utf8(&mut bytes);
        unsafe {
            ff_mac_glyph(
                rect,
                glyph.as_ptr(),
                glyph.len(),
                font.as_ptr(),
                font.len(),
                size,
                color,
            )
        }
    }
    fn image_size(&mut self, path: &str) -> Option<Size> {
        let path = image_path(path)?;
        let size = unsafe { ff_mac_image_size(path.as_ptr(), path.len()) };
        (size.width > 0.0 && size.height > 0.0).then_some(size)
    }
    fn image(&mut self, rect: Rect, path: &str, fit: ImageFit) {
        self.cropped_image(rect, path, fit, ImageCrop::FULL);
    }
    fn raster(&mut self, rect: Rect, image: &ffcrate_image::Image) {
        if rect.visible() {
            let pixels = image.pixels();
            unsafe {
                ff_mac_raster(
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
        unsafe { ff_mac_image(target, path.as_ptr(), path.len(), fit, crop, opacity) }
        if clipped {
            self.pop_clip();
        }
    }
    fn push_clip(&mut self, rect: Rect) {
        self.push_state(false);
        unsafe { ff_mac_clip(rect) }
    }
    fn push_rounded_clip(&mut self, rect: Rect, radius: f32) {
        self.push_state(radius > 0.0);
        unsafe { ff_mac_round_clip(rect, radius) }
    }
    fn pop_clip(&mut self) {
        if self.complex_clip == Some(self.state_depth) {
            self.complex_clip = None;
        }
        self.state_depth = self.state_depth.saturating_sub(1);
        unsafe { ff_mac_unclip() }
    }
}
