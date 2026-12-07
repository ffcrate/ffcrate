use super::MenuBarExtra;
use crate::{Canvas, Color, FileDialog, ImageFit, Point, Rect, WindowSpec};
use std::{ffi::c_void, path::Path};

pub(super) fn run(
    _: *mut c_void,
    _: Option<(u64, &WindowSpec)>,
    _: Option<&MenuBarExtra>,
    _: Option<&crate::DeepLinks>,
    _: bool,
) -> Result<(), String> {
    Err("the native desktop backend is available on macOS and Windows".to_owned())
}
pub(super) fn open(ctx: *mut c_void, id: u64, spec: &WindowSpec) -> Result<(), String> {
    run(ctx, Some((id, spec)), None, None, false)
}
pub(super) fn open_browser(_: &str) -> Result<(), String> {
    Err("no desktop browser backend".into())
}
pub(super) fn show_extra(ctx: *mut c_void, id: u64, spec: &WindowSpec) -> Result<(), String> {
    open(ctx, id, spec)
}
pub(super) fn focus(_: u64) {}
pub(super) fn toggle_maximized(_: u64) {}
pub(super) fn reduced_motion() -> bool {
    false
}
#[cfg(debug_assertions)]
pub(super) fn resident_bytes() -> Option<usize> {
    None
}
pub(super) fn minimize(_: u64) {}
pub(super) fn quit() {}
pub(super) fn register_font(_: &Path) -> Result<(), String> {
    Err("no native font backend".to_owned())
}
pub(super) fn close(_: u64) {}
pub(super) fn invalidate(_: u64) {}
pub(super) fn toggle_fullscreen(_: u64) {}
pub(super) fn clipboard(_: &str) -> Option<u64> {
    None
}
pub(super) fn clipboard_stamp() -> u64 {
    0
}
pub(super) fn paste(_: *mut c_void, _: u64, _: bool) {}
pub(super) fn choose_files(_: u64, _: &FileDialog) -> Result<Vec<String>, String> {
    Err("no native file dialog".into())
}
pub(super) struct NativeCanvas;
impl NativeCanvas {
    pub(super) fn new(_: *mut c_void) -> Self {
        Self
    }
}
impl Canvas for NativeCanvas {
    fn fill(&mut self, _: Rect, _: Color, _: f32) {}
    fn text(&mut self, _: Point, _: &str, _: &str, _: f32, _: bool, _: Color) {}
    fn measure_text(&mut self, _: &str, _: &str, _: f32, _: bool) -> f32 {
        0.0
    }
    fn image(&mut self, _: Rect, _: &str, _: ImageFit) {}
    fn push_clip(&mut self, _: Rect) {}
    fn pop_clip(&mut self) {}
}
