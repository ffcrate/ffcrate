//! A controlled bottom sheet for Canvas and DOM hosts.
#![no_std]

extern crate alloc;

use alloc::{format, string::ToString};
use ffcrate::{
    Action, ActionKind, Align, Animate, Basis, Button, ColorRole, Cursor, Dialog, Edges, Entering,
    Gesture, GestureConfig, GesturePhase, GestureRange, GlobalId, Layer, Model, MotionDirection,
    Node, Placement, Portal, PresencePreset, ScrollEdgeFade, Size, Transition,
};

/// A snap point expressed in logical pixels or as a fraction of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Detent {
    Points(f32),
    Fraction(f32),
}

impl Detent {
    fn height(self, available: f32) -> f32 {
        let value = match self {
            Self::Points(points) => points,
            Self::Fraction(fraction) => available * fraction.clamp(0.0, 1.0),
        };
        if value.is_finite() {
            value.clamp(0.0, available)
        } else {
            0.0
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Modal,
    Persistent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DismissReason {
    Button,
    Backdrop,
    Escape,
    Drag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Dragging,
    Snapped(usize),
    Dismissed(DismissReason),
    Unchanged,
}

/// The selected detent remains stable when the keyboard or window geometry changes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    index: Option<usize>,
    drag: Option<f32>,
}

impl State {
    pub fn index(self) -> Option<usize> {
        self.index
    }

    pub fn snap_to(&mut self, index: usize) {
        self.index = Some(index);
        self.drag = None;
    }

    pub fn dismiss(&mut self) {
        *self = Self::default();
    }

    pub fn load(model: &Model, window: u64, id: GlobalId) -> Self {
        let mut fields = model
            .get(&format!("sheet:{window}:{}", id.key()))
            .split(',');
        Self {
            index: fields.next().and_then(|value| value.parse().ok()),
            drag: fields
                .next()
                .and_then(|value| value.parse::<f32>().ok())
                .filter(|value| value.is_finite()),
        }
    }

    pub fn store(self, model: &mut Model, window: u64, id: GlobalId) {
        let value = self
            .index
            .map_or_else(Default::default, |index| match self.drag {
                Some(drag) => format!("{index},{drag}"),
                None => index.to_string(),
            });
        model.set(format!("sheet:{window}:{}", id.key()), value);
    }
}

/// Reserve four consecutive action IDs starting at `action`.
/// Keep the ID and action range stable while the sheet is mounted.
pub struct BottomSheet<'a> {
    id: GlobalId,
    action: u64,
    title: &'a str,
    detents: &'a [Detent],
    mode: Mode,
    max_width: f32,
    animation_ms: u32,
    backdrop_dismiss: bool,
    escape_dismiss: bool,
    drag_dismiss: bool,
    sequential: bool,
    handle_visible: bool,
}

impl<'a> BottomSheet<'a> {
    /// Declare detents in ascending order. Clamped points retain their index.
    pub fn new(id: GlobalId, action: u64, title: &'a str, detents: &'a [Detent]) -> Self {
        assert!(
            !detents.is_empty(),
            "a bottom sheet needs at least one detent"
        );
        assert!(
            action != 0 && action <= u64::MAX - 3,
            "invalid sheet action range"
        );
        Self {
            id,
            action,
            title,
            detents,
            mode: Mode::Modal,
            max_width: 640.0,
            animation_ms: 220,
            backdrop_dismiss: true,
            escape_dismiss: true,
            drag_dismiss: true,
            sequential: false,
            handle_visible: true,
        }
    }

    pub fn mode(mut self, mode: Mode) -> Self {
        self.mode = mode;
        self
    }
    pub fn max_width(mut self, width: f32) -> Self {
        if width.is_finite() && width > 0.0 {
            self.max_width = width;
        }
        self
    }
    pub fn animation_ms(mut self, milliseconds: u32) -> Self {
        self.animation_ms = milliseconds;
        self
    }
    pub fn dismiss_on_backdrop(mut self, enabled: bool) -> Self {
        self.backdrop_dismiss = enabled;
        self
    }
    pub fn dismiss_on_escape(mut self, enabled: bool) -> Self {
        self.escape_dismiss = enabled;
        self
    }
    pub fn dismiss_on_drag(mut self, enabled: bool) -> Self {
        self.drag_dismiss = enabled;
        self
    }
    pub fn sequential(mut self, enabled: bool) -> Self {
        self.sequential = enabled;
        self
    }
    pub fn show_handle(mut self, visible: bool) -> Self {
        self.handle_visible = visible;
        self
    }

    pub fn open_action(&self) -> u64 {
        self.action
    }
    pub fn close_action(&self) -> u64 {
        self.action + 1
    }
    /// An accessible toggle and the source of the panel's drag gesture.
    pub fn handle_action(&self) -> u64 {
        self.action + 2
    }
    fn layer_action(&self) -> u64 {
        self.action + 3
    }

    fn height(&self, index: usize, available: f32) -> f32 {
        self.detents[..=index.min(self.detents.len() - 1)]
            .iter()
            .fold(0.0_f32, |height, detent| {
                height
                    .max(detent.height(available))
                    .max(48.0_f32.min(available))
            })
    }

    fn available(&self, window: Size, insets: Edges) -> f32 {
        let height = window.height - insets.top.max(0.0);
        if height.is_finite() {
            height.max(0.0)
        } else {
            0.0
        }
    }

    /// Build a sheet with a pinned header/footer and an independently scrolling body.
    /// The host bounds the layer to the visible keyboard viewport.
    pub fn render(
        &self,
        state: State,
        window: Size,
        insets: Edges,
        header: Option<Node>,
        body: impl IntoIterator<Item = Node>,
        footer: Option<Node>,
    ) -> Option<Node> {
        let index = state.index?.min(self.detents.len() - 1);
        let available = self.available(window, insets);
        let height = (self.height(index, available) - state.drag.unwrap_or(0.0))
            .clamp(48.0_f32.min(available), available);
        let width = (window.width - 2.0 * insets.left.max(insets.right).max(0.0))
            .clamp(0.0, self.max_width);
        let scrolling = Node::scroll_view()
            .key(self.id.key().rotate_left(17))
            .flex(1.0)
            .flex_basis(Basis::Pixels(0.0))
            .gap(10.0)
            .content_padding(Edges::axes(16.0, 8.0))
            .scroll_edge_fade(ScrollEdgeFade::new(12.0).color_role(ColorRole::Surface))
            .children(body);
        let mut panel = Node::column()
            .key(self.id.key())
            .named_component("BottomSheet")
            .accessible_name(self.title)
            .background_role(ColorRole::Surface)
            .border_role(ColorRole::Border)
            .radius(15.0)
            .clip_children()
            .width(width)
            .height(height)
            .padding_edges(Edges {
                bottom: insets.bottom.max(0.0).min(42.0) + 8.0,
                ..Edges::default()
            });
        if state.drag.is_none() && self.animation_ms > 0 {
            panel = panel
                .transition(Transition::new(Animate::Height, self.animation_ms))
                .entering(
                    Entering::preset(PresencePreset::Slide(MotionDirection::Down))
                        .duration(self.animation_ms),
                );
        }
        if self.handle_visible {
            panel = panel.child(self.handle(index));
        }
        panel = panel.children(header).child(scrolling).children(footer);
        let dismiss = if self.escape_dismiss || self.backdrop_dismiss {
            self.layer_action()
        } else {
            0
        };
        Some(match self.mode {
            Mode::Modal => Dialog::bottom_docked(self.id, self.title, panel)
                .dismiss_on_outside(self.backdrop_dismiss)
                .on_dismiss(dismiss)
                .into(),
            Mode::Persistent => {
                Portal::new(self.id, panel)
                    .layer(
                        Layer::anchored(0, Placement::BottomDock)
                            .on_dismiss(if self.escape_dismiss { dismiss } else { 0 }),
                    )
                    .into()
            }
        })
    }

    /// A regular accessible button for a custom sheet header or footer.
    pub fn close_button(&self, label: &str) -> Node {
        Button::new(self.close_action(), self.close_action(), label)
            .touch_target(true)
            .into()
    }

    fn handle(&self, index: usize) -> Node {
        let id = self.handle_action();
        let mut grip = Node::pressable()
            .key(id)
            .action(id)
            .height(32.0)
            .align(Align::Center)
            .justify_content(ffcrate::Distribution::Center)
            .cursor(Cursor::Grab)
            .accessible_name(if index + 1 < self.detents.len() {
                "Expand bottom sheet"
            } else if self.detents.len() > 1 {
                "Collapse bottom sheet"
            } else {
                "Resize bottom sheet"
            })
            .gestures(Gesture::TAP | Gesture::PAN)
            .gesture_config(GestureConfig {
                pan_activation_y: Some(GestureRange::new(-6.0, 6.0)),
                pan_failure_x: Some(GestureRange::new(-18.0, 18.0)),
                max_pointers: 1,
                ..GestureConfig::default()
            })
            .child(
                Node::spacer()
                    .width(42.0)
                    .height(5.0)
                    .radius(3.0)
                    .background_role(ColorRole::Muted),
            );
        for phase in [
            GesturePhase::Began,
            GesturePhase::Changed,
            GesturePhase::Ended,
            GesturePhase::Cancelled,
        ] {
            grip = grip.on_gesture(Gesture::PAN, phase, id);
        }
        grip
    }

    /// Call from Scene::update. Unrelated actions leave the sheet untouched.
    pub fn update(
        &self,
        state: &mut State,
        action: &Action,
        window: Size,
        insets: Edges,
    ) -> Option<Change> {
        if action.id == self.open_action() && action.kind == ActionKind::Press {
            state.snap_to(0);
            return Some(Change::Snapped(0));
        }
        let index = state.index?.min(self.detents.len() - 1);
        if action.kind == ActionKind::Press && action.id == self.close_action() {
            state.dismiss();
            return Some(Change::Dismissed(DismissReason::Button));
        }
        if action.kind == ActionKind::Press && action.id == self.layer_action() {
            let reason = match action.value.as_str() {
                "outside" if self.backdrop_dismiss => DismissReason::Backdrop,
                "" if self.escape_dismiss => DismissReason::Escape,
                _ => return Some(Change::Unchanged),
            };
            state.dismiss();
            return Some(Change::Dismissed(reason));
        }
        if action.id != self.handle_action() {
            return None;
        }
        if action.kind == ActionKind::Press {
            let last = self.detents.len() - 1;
            if last == 0 {
                return Some(Change::Unchanged);
            }
            let next = if index < last { index + 1 } else { index - 1 };
            state.snap_to(next);
            return Some(Change::Snapped(next));
        }
        let gesture = action.gesture?;
        if gesture.gesture != Gesture::PAN {
            return None;
        }
        let translation = if gesture.translation.y.is_finite() {
            gesture.translation.y
        } else {
            0.0
        };
        match gesture.phase {
            GesturePhase::Began | GesturePhase::Changed => {
                state.drag = Some(translation);
                Some(Change::Dragging)
            }
            GesturePhase::Cancelled => {
                state.drag = None;
                Some(Change::Snapped(index))
            }
            GesturePhase::Ended => {
                let available = self.available(window, insets);
                let velocity = if gesture.velocity.y.is_finite() {
                    gesture.velocity.y.clamp(-2_000.0, 2_000.0)
                } else {
                    0.0
                };
                let height = self.height(index, available) - translation - velocity * 0.12;
                if self.drag_dismiss
                    && (!self.sequential || index == 0)
                    && height < self.height(0, available) * 0.6
                {
                    state.dismiss();
                    return Some(Change::Dismissed(DismissReason::Drag));
                }
                let low = if self.sequential {
                    index.saturating_sub(1)
                } else {
                    0
                };
                let high = if self.sequential {
                    (index + 1).min(self.detents.len() - 1)
                } else {
                    self.detents.len() - 1
                };
                let best = (low..=high).fold(index, |best, candidate| {
                    if (self.height(candidate, available) - height).abs()
                        < (self.height(best, available) - height).abs()
                    {
                        candidate
                    } else {
                        best
                    }
                });
                state.snap_to(best);
                Some(Change::Snapped(best))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffcrate::{GestureEvent, Point};

    const SIZE: Size = Size::new(390.0, 800.0);
    const POINTS: [Detent; 3] = [
        Detent::Points(160.0),
        Detent::Fraction(0.5),
        Detent::Fraction(0.9),
    ];

    fn end(sheet: &BottomSheet<'_>, state: &mut State, delta: f32, velocity: f32) -> Change {
        let mut action = Action::new(
            sheet.handle_action(),
            sheet.handle_action(),
            ActionKind::PanEnd,
        );
        let mut gesture = GestureEvent::new(Gesture::PAN, GesturePhase::Ended, Point::default());
        gesture.translation.y = delta;
        gesture.velocity.y = velocity;
        action.gesture = Some(gesture);
        sheet
            .update(state, &action, SIZE, Edges::default())
            .unwrap()
    }

    #[test]
    fn a_fling_uses_projection_and_sequential_policy() {
        for (sequential, next) in [(false, 2), (true, 1)] {
            let sheet =
                BottomSheet::new(GlobalId::new(1), 100, "Filters", &POINTS).sequential(sequential);
            let mut state = State::default();
            state.snap_to(0);
            assert_eq!(
                end(&sheet, &mut state, -220.0, -1800.0),
                Change::Snapped(next)
            );
            assert_eq!(state.index(), Some(next));
        }
    }

    #[test]
    fn dismissal_preserves_reasons_and_respects_policies() {
        let sheet = BottomSheet::new(GlobalId::new(9), 100, "Filters", &POINTS)
            .dismiss_on_backdrop(false)
            .dismiss_on_drag(false);
        let mut state = State::default();
        state.snap_to(0);
        assert_eq!(end(&sheet, &mut state, 350.0, 800.0), Change::Snapped(0));
        let mut action = Action::new(9, sheet.layer_action(), ActionKind::Press);
        action.value = "outside".into();
        assert_eq!(
            sheet.update(&mut state, &action, SIZE, Edges::default()),
            Some(Change::Unchanged)
        );
        action.value.clear();
        assert_eq!(
            sheet.update(&mut state, &action, SIZE, Edges::default()),
            Some(Change::Dismissed(DismissReason::Escape))
        );
        assert_eq!(state.index(), None);
    }
}
