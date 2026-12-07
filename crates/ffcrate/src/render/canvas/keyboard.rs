use crate::{Axis, NodeKind, Rect, Size};

use super::{Hit, Ui};

const GAP: f32 = 8.0;

#[derive(Default)]
pub(super) struct KeyboardViewport {
    top: Option<f32>,
    focus: Option<u64>,
    parent: Option<u64>,
    content_bottom: Option<f32>,
    pan: f32,
    reveal: bool,
    edited: bool,
}

impl KeyboardViewport {
    pub(super) fn overlap(&self, area: Rect, gap: f32) -> f32 {
        self.top
            .map_or(0.0, |top| (area.y + area.height + gap - top).max(0.0))
    }

    pub(super) fn edited(&mut self) {
        self.edited = self.top.is_some();
    }

    pub(super) fn needs_repaint(&self) -> bool {
        self.reveal
    }

    pub(super) fn scrollport(&self, key: u64, axis: Axis, mut area: Rect) -> Rect {
        if axis == Axis::Vertical
            && self.parent == Some(key)
            && let Some(top) = self.top
        {
            area.height = area.height.min((top - area.y).max(0.0));
        }
        area
    }

    pub(super) fn bottom_padding(&self, key: u64) -> f32 {
        if self.parent == Some(key) { GAP } else { 0.0 }
    }

    pub(super) fn scroll_offset(&mut self, key: u64, origin: f32, viewport: Rect) -> Option<f32> {
        if self.parent != Some(key) {
            return None;
        }
        let bottom = self.content_bottom.take()?;
        Some((origin + bottom + GAP - (viewport.y + viewport.height)).max(0.0))
    }
}

impl Ui {
    #[cfg(all(debug_assertions, feature = "agent", feature = "desktop"))]
    pub(crate) fn keyboard_top(&self) -> Option<f32> {
        self.keyboard.top
    }

    /// Pass the y-coordinate of the top of a docked software keyboard in
    /// canvas coordinates. Pass `None` when the keyboard is dismissed.
    pub fn set_keyboard_viewport(&mut self, top: Option<f32>) {
        let top = top.filter(|value| value.is_finite() && *value >= 0.0);
        if self.keyboard.top != top {
            self.keyboard.top = top;
            self.keyboard.reveal = true;
        }
    }

    pub(super) fn keyboard_keeps_focus(&self, hit: &Hit) -> bool {
        self.keyboard.top.is_some()
            && !matches!(hit.kind, NodeKind::Input | NodeKind::TextArea)
            && hit.keyboard_scope.is_some()
            && self
                .focused_edit_hit()
                .is_some_and(|editor| editor.keyboard_scope == hit.keyboard_scope)
    }

    pub(super) fn keyboard_frame(&mut self, size: Size) -> (Rect, Rect) {
        let area = Rect::new(0.0, 0.0, size.width.max(0.0), size.height.max(0.0));
        let reveal = core::mem::take(&mut self.keyboard.reveal);
        self.keyboard.content_bottom = None;
        let Some(top) = self.keyboard.top.map(|top| top.min(area.height)) else {
            self.keyboard.focus = None;
            self.keyboard.parent = None;
            self.keyboard.pan = 0.0;
            return (area, area);
        };
        let clip = Rect::new(0.0, 0.0, area.width, top);
        let focus = self
            .focused_edit_hit()
            .filter(|hit| !hit.read_only && hit.keyboard_scope.is_none());
        let Some(focus) = focus else {
            self.keyboard.focus = None;
            self.keyboard.parent = None;
            self.keyboard.pan = 0.0;
            return (area, clip);
        };
        if reveal || self.keyboard.focus != Some(focus.key) {
            let old_pan = self.keyboard.pan;
            let mut parent = focus.scroll;
            let mut selected = None;
            while let Some(key) = parent {
                let Some(hit) = self.hits.iter().find(|hit| hit.key == key) else {
                    break;
                };
                if hit.scroll_axis == Axis::Vertical && hit.area.y + GAP + old_pan < top {
                    selected = Some(hit);
                    break;
                }
                parent = hit.scroll;
            }

            let caret = self.edits.get(&focus.key).map(|edit| edit.caret);
            let (parent, wanted, pan) = if let Some(parent) = selected {
                let visible_top = parent.area.y.max(parent.clip.y).max(0.0);
                let edge = focus_edge(focus, caret, (top - visible_top - GAP).max(0.0));
                let offset = self
                    .scroll
                    .get(&parent.key)
                    .map_or(0.0, |scroll| scroll.offset);
                (Some(parent.key), Some(edge - parent.area.y + offset), 0.0)
            } else if self.layers.focus_floor() == 0 {
                let edge = focus_edge(focus, caret, (top - GAP).max(0.0));
                (None, None, (edge + old_pan + GAP - top).max(0.0))
            } else {
                // Dialogs already place their content inside the visible viewport.
                (None, None, 0.0)
            };
            self.keyboard.focus = self.focus;
            self.keyboard.parent = parent;
            self.keyboard.content_bottom = wanted;
            self.keyboard.pan = pan;
        }
        (
            Rect::new(area.x, area.y - self.keyboard.pan, area.width, area.height),
            clip,
        )
    }

    pub(super) fn finish_keyboard_layout(&mut self) {
        if !core::mem::take(&mut self.keyboard.edited) {
            return;
        }
        if let Some(top) = self.keyboard.top
            && let Some(hit) = self.focused_edit_hit()
            && hit.keyboard_scope.is_none()
        {
            let start = hit.clip.y.max(0.0);
            let caret = self.edits.get(&hit.key).map(|edit| edit.caret);
            self.keyboard.reveal |=
                focus_edge(hit, caret, (top - start - GAP).max(0.0)) > top - GAP + 0.5;
        }
    }
}

fn focus_edge(hit: &Hit, caret: Option<usize>, available: f32) -> f32 {
    let bottom = hit.area.y + hit.area.height;
    if hit.area.height <= available {
        return bottom;
    }
    caret
        .and_then(|caret| {
            hit.lines
                .iter()
                .rev()
                .find(|row| row.positions.iter().any(|(byte, _)| *byte == caret))
        })
        .map_or(bottom, |row| (row.y + 12.0).min(bottom))
}
