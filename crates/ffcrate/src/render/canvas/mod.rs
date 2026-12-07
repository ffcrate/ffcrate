use alloc::{collections::BTreeMap, format, rc::Rc, string::String, vec::Vec};

use crate::input::{gesture_action, pointer_action};
use crate::layout::{self, UNBOUNDED};
use crate::widgets::keyboard::KeyboardLayout;
use crate::{
    Action, ActionKind, Affine, Axis, Color, ColorRole, ContextMenu, Cursor, Edges, Gesture,
    GestureBinding, GestureConfig, GestureDetector, GestureEvent, GesturePhase, Node, NodeKind,
    Point, PointerEvent, PointerPhase, Rect, RichCommand, RichDocument, Size, WindowControl,
};

mod edit;
mod events;
mod frame_effects;
mod keys;
mod paint;
mod surface;
pub use surface::{Canvas, FontTraits};
mod accessibility;
mod hero;
#[cfg(all(debug_assertions, feature = "desktop"))]
mod inspection;
mod keyboard;
mod layers;
mod layout_cache;
mod lifecycle;
mod menu;
mod snapshot;
pub use accessibility::{AccessibilityAction, AccessibleNode, AccessibleRole};
mod pin;
mod reveal;
mod rich_paint;
mod scroll;
mod select;
mod shaders;
mod sortable;
mod toast;
mod visual;
use edit::Edit;
use scroll::{Bounds as ScrollBounds, Position as ScrollPosition, Scrollbar, Velocity, axis_value};
pub use scroll::{ScrollEdgeFade, ScrollPhysics, ScrollbarVisibility};
#[cfg(all(debug_assertions, feature = "desktop"))]
pub(crate) use visual::key as inspect_key;
use visual::{Fade, Frame, Preparation, StyleInputs, Visuals};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Tab,
    Enter,
    Escape,
    Space,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Backspace,
    Delete,
    A,
    C,
    V,
    X,
    F11,
    Z,
    Y,
    PageUp,
    PageDown,
    F12,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub shortcut: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Pointer(PointerEvent),
    Wheel { position: Point, dx: f32, dy: f32 },
    Magnify { position: Point, scale: f32 },
    TrackpadGesture(GestureEvent),
    Key { key: Key, modifiers: Modifiers },
    Text(String),
    Paste(RichDocument),
    FilesDropped { position: Point, files: Vec<String> },
    ContextMenu(Point),
    Tick(u64),
    Focus,
    Blur,
}

#[derive(Default)]
pub struct UiResponse {
    pub actions: Vec<Action>,
    pub redraw: bool,
    pub clipboard: Option<String>,
    pub request_paste: bool,
    pub rich_clipboard: Option<RichDocument>,
    pub window_control: Option<WindowControl>,
    pub open_browser: Option<String>,
}

#[derive(Clone)]
struct InputLine {
    y: f32,
    positions: Vec<(usize, f32)>,
}

#[derive(Clone)]
struct Hit {
    key: u64,
    action: u64,
    kind: NodeKind,
    semantic: crate::Semantic,
    area: Rect,
    clip: Rect,
    gestures: Gesture,
    passive_hover: bool,
    gesture_config: Option<GestureConfig>,
    gesture_bindings: Vec<GestureBinding>,
    pointer_action: u64,
    text_shortcuts: (u64, u64),
    sort_handle: Option<(u64, u64)>,
    scroll: Option<u64>,
    max_scroll: f32,
    scroll_extent: f32,
    scroll_axis: Axis,
    axis_only: bool,
    scrollbar: Option<Scrollbar>,
    keyboard_scope: Option<u64>,
    right_to_left: bool,
    item: Option<u64>,
    link: Option<String>,
    focusable: bool,
    auto_grow: bool,
    read_only: bool,
    masked_input: bool,
    #[cfg(all(feature = "desktop", any(target_os = "ios", target_os = "android")))]
    input_kind: crate::InputKind,
    choice: Option<crate::widgets::forms::Choice>,
    file_drop: Option<alloc::boxed::Box<crate::FileDialog>>,
    lines: Vec<InputLine>,
    images: Vec<(Rect, core::ops::Range<usize>)>,
    context_menu: Option<(ContextMenu, crate::Theme)>,
    window_drag: bool,
    window_control: Option<WindowControl>,
    ripple: bool,
    drawing: Option<crate::render::paint::drawing::DrawingViewport>,
}

impl Hit {
    fn pointer_position(&self, point: Point) -> Point {
        self.drawing.map_or(point, |viewport| viewport.local(point))
    }
    fn scroll_geometry(&self) -> (Axis, ScrollBounds, f32) {
        (
            self.scroll_axis,
            ScrollBounds {
                max: self.max_scroll,
                extent: self.scroll_extent,
            },
            if self.right_to_left && self.scroll_axis == Axis::Horizontal {
                -1.0
            } else {
                1.0
            },
        )
    }

    fn tabbable(&self) -> bool {
        self.focusable
            && self.choice.is_none_or(|choice| choice.tab_stop)
            && !matches!(
                self.semantic,
                crate::Semantic::SelectSearch { .. }
                    | crate::Semantic::ListOption { .. }
                    | crate::Semantic::CalendarDay { active: false, .. }
            )
    }

    fn contains(&self, point: Point) -> bool {
        self.area.contains(point) && self.clip.contains(point)
    }

    fn text_position(&self, at: Point) -> Option<usize> {
        self.lines
            .iter()
            .min_by(|a, b| ((a.y - at.y).abs()).total_cmp(&(b.y - at.y).abs()))
            .and_then(|line| {
                line.positions
                    .iter()
                    .min_by(|a, b| ((a.1 - at.x).abs()).total_cmp(&(b.1 - at.x).abs()))
            })
            .map(|(index, _)| *index)
    }
}

struct Capture {
    pointer: u32,
    hit: Hit,
    detector: GestureDetector,
    start: Point,
    last: Point,
    scroll_allowed: bool,
    scrolling: Option<u64>,
    velocity: Velocity,
}

#[derive(Clone, Copy)]
struct InputRegion {
    area: Rect,
    clip: Rect,
    start: usize,
    end: usize,
    cursor_start: usize,
    order: usize,
    surface: Option<SurfaceAction>,
}

#[derive(Clone, Copy)]
struct SurfaceAction {
    key: u64,
    id: u64,
}

struct ScrollbarDrag {
    pointer: u32,
    key: u64,
    start: Point,
    offset: f32,
}

const RIPPLE_MS: u64 = 420;

struct Ripple {
    origin: Point,
    started: u64,
}

impl Ripple {
    fn paint(&self, area: Rect, clip: Rect, node: &Node, now: u64, canvas: &mut dyn Canvas) {
        let fraction = now.saturating_sub(self.started) as f32 / RIPPLE_MS as f32;
        if fraction >= 1.0 {
            return;
        }
        let color = node.style.ripple;
        let opacity = (1.0 - fraction * fraction) * color.a as f32;
        let center = Point::new(
            (area.x + self.origin.x).clamp(area.x, area.x + area.width),
            (area.y + self.origin.y).clamp(area.y, area.y + area.height),
        );
        let far = Point::new(
            if center.x - area.x < area.width / 2.0 {
                area.x + area.width
            } else {
                area.x
            },
            if center.y - area.y < area.height / 2.0 {
                area.y + area.height
            } else {
                area.y
            },
        );
        let remaining = 1.0 - fraction;
        let radius = 2.0 + center.distance(far) * (1.0 - remaining * remaining * remaining);
        canvas.push_clip(clip);
        canvas.push_rounded_clip(area, node.style.radius);
        canvas.ellipse(
            Rect::new(
                center.x - radius,
                center.y - radius,
                radius * 2.0,
                radius * 2.0,
            ),
            color.with_alpha(opacity as u8),
        );
        canvas.pop_clip();
        canvas.pop_clip();
    }
}

fn stripes(canvas: &mut dyn Canvas, rect: Rect, clip: Rect, radius: f32, now: u64, tint: Color) {
    let visible = rect.intersection(clip);
    if !visible.visible() {
        return;
    }
    let pitch = 14.0;
    let phase = (now % 680) as f32 / 680.0 * pitch;
    canvas.push_clip(visible);
    canvas.push_rounded_clip(rect, radius);
    let mut y = visible.y;
    while y < visible.y + visible.height {
        let row = y - rect.y;
        let start = rect.x + phase - row;
        let distance = visible.x - start;
        let mut x = visible.x - ((distance % pitch + pitch) % pitch);
        let height = 2.0_f32.min(visible.y + visible.height - y);
        while x < visible.x + visible.width {
            canvas.fill(Rect::new(x, y, 5.0, height), tint, 0.0);
            x += pitch;
        }
        y += height;
    }
    canvas.pop_clip();
    canvas.pop_clip();
}

#[derive(Default)]
pub struct Ui {
    hits: Vec<Hit>,
    accessibility: Vec<AccessibleNode>,
    accessibility_parent: u64,
    accessibility_collapsed: bool,
    component_frames: BTreeMap<u64, Rect>,
    video_frames: BTreeMap<u64, (Rect, Rect)>,
    edits: BTreeMap<u64, Edit>,
    scroll: BTreeMap<u64, ScrollPosition>,
    anchored_rows: BTreeMap<u64, (crate::widgets::feed::Rows, f32)>,
    feed_positions: BTreeMap<u64, (u64, crate::FeedViewport)>,
    feed_events: BTreeMap<u64, Action>,
    scroll_physics: ScrollPhysics,
    scrollport: Rect,
    input_regions: Vec<InputRegion>,
    scrollbar_hover: Option<u64>,
    scrollbar_drag: Option<ScrollbarDrag>,
    sticky_offsets: BTreeMap<u64, f32>,
    reveal_ranges: BTreeMap<u64, f32>,
    select_active: BTreeMap<u64, (u64, usize)>,
    scroll_ends: BTreeMap<u64, u64>,
    scroll_end_events: Vec<Action>,
    focus: Option<u64>,
    keyboard: keyboard::KeyboardViewport,
    file_hover: Option<u64>,
    file_pointer: Option<Point>,
    pointer: Option<Point>,
    cursor_regions: Vec<(Rect, Cursor)>,
    paint_cursor: Cursor,
    capture: Option<Capture>,
    sortable: sortable::State,
    pending_taps: BTreeMap<u64, (Hit, GestureDetector)>,
    hover_gesture: Option<Hit>,
    hover_tracking: bool,
    hover_updates: Vec<Action>,
    hover_redraw: bool,
    paint_order: usize,
    paint_hover_floor: usize,
    painting_inert: bool,
    now: u64,
    flash_rows: usize,
    #[cfg(debug_assertions)]
    drawn: usize,
    #[cfg(all(debug_assertions, feature = "desktop"))]
    inspection_key: Option<u64>,
    #[cfg(all(debug_assertions, feature = "desktop"))]
    inspection_bounds: Option<(Rect, Rect, crate::Theme)>,
    #[cfg(all(debug_assertions, feature = "desktop"))]
    inspection_regions: inspection::Regions,
    menu: Option<menu::State>,
    menu_hold: Option<menu::Hold>,
    preview_source: Option<(Node, Rect, u64)>,
    #[cfg(feature = "webview")]
    web_frames: BTreeMap<u64, (Rect, Rect)>,
    ripples: BTreeMap<u64, Ripple>,
    visuals: Visuals,
    preparation: Option<Preparation>,
    prepared_tree: Option<(Option<StyleInputs>, Rc<crate::widgets::layers::LayerTree>)>,
    layout_cache: layout_cache::LayoutCache,
    lifecycle: lifecycle::Lifecycle,
    heroes: hero::State,
    animation_transform: Option<Affine>,
    animation_scroll: Point,
    layout_origin: Point,
    painting_exit: bool,
    navigation: Vec<(u64, u64)>,
    screen_widgets: BTreeMap<u64, Vec<(u64, u64)>>,
    layers: layers::State,
    toast_timers: toast::Timers,
    toast_insets: Edges,
    skeleton_visible: bool,
    shaders: shaders::Shaders,
    right_to_left: bool,
}

impl Ui {
    pub fn new() -> Self {
        Self::default()
    }
    /// Honor a platform or application preference for reduced motion.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        if self.visuals.animations.reduced != reduced {
            self.prepared_tree = None;
            self.layout_cache.clear();
        }
        self.visuals.animations.reduced = reduced;
        if reduced {
            self.stop_scrolling();
        }
    }

    /// Inset viewport toasts around cutouts, home indicators or application chrome.
    pub fn set_toast_insets(&mut self, insets: Edges) {
        self.toast_insets = insets;
    }

    /// Select touch physics while keeping the scroll offsets of mounted views.
    pub fn set_scroll_physics(&mut self, profile: ScrollPhysics) {
        if self.scroll_physics != profile {
            self.scroll_physics = profile;
            self.stop_scrolling();
        }
    }

    fn motion_profile(&self) -> ScrollPhysics {
        if self.visuals.animations.reduced {
            ScrollPhysics::Direct
        } else {
            self.scroll_physics
        }
    }

    fn stop_scrolling(&mut self) {
        for position in self.scroll.values_mut() {
            position.stop();
        }
    }
    pub fn layout_rows(&self) -> usize {
        self.flash_rows
    }
    #[cfg(all(debug_assertions, feature = "desktop"))]
    pub(crate) fn drawn(&self) -> usize {
        self.drawn
    }
    #[cfg(all(debug_assertions, feature = "desktop"))]
    pub(crate) fn hovered_action(&self) -> Option<u64> {
        self.hit_at(self.pointer?).map(|hit| hit.action)
    }

    pub fn focused(&self) -> Option<u64> {
        self.focus
    }

    /// Whether the host should supply text input for the currently focused node.
    pub fn accepts_text(&self) -> bool {
        self.focused_edit().is_some_and(|hit| !hit.read_only)
    }

    /// Focus a mounted interactive node by its explicit key.
    pub fn focus_widget(&mut self, target: u64, select_all: bool) -> bool {
        if !self.hits[self.layers.focus_floor()..]
            .iter()
            .any(|hit| hit.key == target && hit.focusable)
        {
            return false;
        }
        self.focus = Some(target);
        self.reveal_focused_tab();
        if select_all && let Some(edit) = self.edits.get_mut(&target) {
            edit.anchor = 0;
            edit.caret = edit.text.len();
            edit.follow_caret = true;
        }
        true
    }

    pub fn is_window_drag_region(&self, point: Point) -> bool {
        self.window_hit_at(point).is_some_and(|(drag, _)| drag)
    }

    /// Look up the caption control under this point in the current hit tree.
    pub fn window_control_at(&self, point: Point) -> Option<WindowControl> {
        self.window_hit_at(point).and_then(|(_, control)| control)
    }

    pub(crate) fn window_hit_at(&self, point: Point) -> Option<(bool, Option<WindowControl>)> {
        if self.menu.is_some() {
            return None;
        }
        self.hit_at(point)
            .map(|hit| (hit.window_drag, hit.window_control))
    }

    /// Look up the cursor in the most recently painted frame using window coordinates.
    pub fn cursor_at(&self, point: Point) -> Cursor {
        if self.menu.is_some() {
            return Cursor::Default;
        }
        if self.sortable.grabbing() {
            return Cursor::Grabbing;
        }
        let start = self
            .pointer_region_at(point)
            .map_or(0, |region| region.cursor_start);
        self.cursor_regions[start..]
            .iter()
            .rev()
            .find(|(bounds, _)| bounds.contains(point))
            .map_or(Cursor::Default, |(_, cursor)| *cursor)
    }

    fn file_drop_hit(&self, point: Point) -> Option<&Hit> {
        if self.menu.is_some() {
            return None;
        }
        self.hits[self.pointer_floor(point)..]
            .iter()
            .rev()
            .find(|hit| hit.file_drop.is_some() && hit.contains(point))
    }

    /// Track an OS file drag over the current view and return acceptance and repaint flags.
    pub fn track_file_drag(&mut self, position: Option<Point>) -> (bool, bool) {
        self.file_pointer = position;
        self.refresh_file_hover()
    }

    fn refresh_file_hover(&mut self) -> (bool, bool) {
        let key = self
            .file_pointer
            .and_then(|point| self.file_drop_hit(point))
            .map(|hit| hit.key);
        (
            key.is_some(),
            core::mem::replace(&mut self.file_hover, key) != key,
        )
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn file_dialog(&self, target: u64, action: u64) -> Option<crate::FileDialog> {
        self.hits[self.layers.focus_floor()..]
            .iter()
            .find_map(|hit| {
                ((target == 0 || hit.key == target) && hit.action == action)
                    .then(|| hit.file_drop.as_deref().cloned())
                    .flatten()
            })
    }

    pub fn document(&self, key: u64) -> Option<&RichDocument> {
        self.edits.get(&key)?.document()
    }

    pub fn focused_rich(&self) -> bool {
        self.focus.and_then(|key| self.document(key)).is_some()
    }

    pub fn edit_rich(&mut self, key: u64, command: RichCommand) -> UiResponse {
        let mut response = UiResponse::default();
        let Some(hit) = self.hits[self.layers.focus_floor()..]
            .iter()
            .find(|hit| hit.focusable && !hit.read_only && hit.key == key)
        else {
            return response;
        };
        let Some(edit) = self
            .edits
            .get_mut(&key)
            .filter(|edit| edit.document().is_some())
        else {
            return response;
        };
        self.focus = Some(key);
        if edit.apply(command) {
            let hit = hit.clone();
            self.editor_changed(&hit, &mut response);
        } else {
            selected(hit, edit, &mut response);
        }
        response.redraw = true;
        response
    }

    pub(crate) fn invalidate_layout(&mut self) {
        self.preparation = None;
        self.prepared_tree = None;
        // An exiting panel still paints the old subtree and its original bounds.
        if self.layout_cache.has_layers() {
            self.lifecycle.retain_exit_layouts(&mut self.layout_cache);
        }
        self.layout_cache.clear();
    }

    fn editor_changed(&mut self, hit: &Hit, response: &mut UiResponse) {
        changed(hit, &self.edits[&hit.key], response);
        self.keyboard.edited();
        if hit.auto_grow {
            self.prepared_tree = None;
            self.layout_cache.clear();
        }
    }
}

pub(crate) fn child_path(parent: u64, index: usize) -> u64 {
    parent
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add(index as u64 + 1)
}

fn outline_width(area: Rect) -> f32 {
    (area.width.min(area.height) / 2.0).clamp(0.0, 1.0)
}

fn paint_outline(area: Rect, color: Color, radius: f32, canvas: &mut dyn Canvas) {
    paint_outline_width(area, color, radius, outline_width(area), canvas);
}

fn paint_outline_width(area: Rect, color: Color, radius: f32, width: f32, canvas: &mut dyn Canvas) {
    let width = width.min(area.width.min(area.height) * 0.5);
    if width <= 0.0 || color.a == 0 {
        return;
    }
    if radius <= width / 2.0 {
        canvas.fill(Rect::new(area.x, area.y, area.width, width), color, 0.0);
        canvas.fill(
            Rect::new(area.x, area.y + area.height - width, area.width, width),
            color,
            0.0,
        );
        let y = area.y + width;
        let height = area.height - 2.0 * width;
        canvas.fill(Rect::new(area.x, y, width, height), color, 0.0);
        canvas.fill(
            Rect::new(area.x + area.width - width, y, width, height),
            color,
            0.0,
        );
        return;
    }

    let centerline = area.inset(Edges::all(width / 2.0));
    let path = rounded_outline(centerline, (radius - width / 2.0).max(0.0));
    canvas.stroke_path(&path, width, color);
}

fn rounded_outline(centerline: Rect, radius: f32) -> [Point; 21] {
    let radius = radius.min(centerline.width.min(centerline.height) / 2.0);
    let left = centerline.x + radius;
    let top = centerline.y + radius;
    let right = centerline.x + centerline.width - radius;
    let bottom = centerline.y + centerline.height - radius;
    const ARC: [(f32, f32); 5] = [
        (0.0, 1.0),
        (0.382_683_43, 0.923_879_5),
        (
            core::f32::consts::FRAC_1_SQRT_2,
            core::f32::consts::FRAC_1_SQRT_2,
        ),
        (0.923_879_5, 0.382_683_43),
        (1.0, 0.0),
    ];
    let mut path = [Point::default(); 21];
    for (index, (sine, cosine)) in ARC.into_iter().enumerate() {
        let x = radius * sine;
        let y = radius * cosine;
        path[index] = Point::new(right + x, top - y);
        path[5 + index] = Point::new(right + y, bottom + x);
        path[10 + index] = Point::new(left - x, bottom + y);
        path[15 + index] = Point::new(left - y, top - x);
    }
    path[20] = path[0];
    path
}

pub(crate) fn screen_path(frame: &crate::navigation::NavigationFrame) -> u64 {
    frame.stack.rotate_left(17) ^ frame.active.wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

fn scope_keys(node: &mut Node, scope: u64) {
    if node.global.is_some() {
        return;
    }
    if node.key != 0 {
        node.key = child_path(scope, node.key as usize) | (1 << 63);
    }
    for child in &mut node.children {
        scope_keys(child, scope);
    }
}

fn has_mounted_pan(node: &Node, key: u64) -> bool {
    !node.inert
        && node.style.opacity > 0.0
        && ((node.key == key && node.enabled && node.gestures.contains(Gesture::PAN))
            || node
                .children
                .iter()
                .any(|child| has_mounted_pan(child, key)))
}

fn reverse_horizontal_key(key: Key) -> Key {
    match key {
        Key::Left => Key::Right,
        Key::Right => Key::Left,
        _ => key,
    }
}

fn paragraph_rtl(text: &str, offset: usize, fallback: bool) -> bool {
    let start = text[..offset].rfind('\n').map_or(0, |index| index + 1);
    let paragraph = text[start..].split('\n').next().unwrap_or_default();
    for ch in paragraph.chars() {
        match ch {
            '\u{061c}' | '\u{200f}' => return true,
            '\u{200e}' => return false,
            _ if ch.is_alphabetic() => {
                return matches!(
                    ch,
                    '\u{0590}'..='\u{08ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}'
                );
            }
            _ => {}
        }
    }
    fallback
}

fn reveal(offset: f32, point: f32, viewport: f32) -> f32 {
    if point < offset {
        point
    } else if point > offset + viewport {
        point - viewport
    } else {
        offset
    }
}

fn changed(hit: &Hit, edit: &Edit, response: &mut UiResponse) {
    response.redraw = true;
    if hit.action != 0 {
        let mut action = Action::new(hit.key, hit.action, ActionKind::Change);
        action.value = edit
            .document()
            .map_or_else(|| edit.text.clone(), RichDocument::plain_text);
        action.rich = edit.change();
        response.actions.push(action);
    }
}

fn selected(hit: &Hit, edit: &Edit, response: &mut UiResponse) {
    if hit.action != 0
        && let Some(change) = edit.change()
    {
        let mut action = Action::new(hit.key, hit.action, ActionKind::Selection);
        action.rich = Some(change);
        response.actions.push(action);
    }
}

fn emit(hit: &Hit, mut event: GestureEvent, response: &mut UiResponse) {
    if event.gesture == Gesture::TAP && event.phase == GesturePhase::Ended {
        response.window_control = hit.window_control;
    }
    event.position = hit.pointer_position(event.position);
    if let Some(mut action) =
        gesture_action(hit.key, hit.action, hit.item, &hit.gesture_bindings, event)
    {
        let bounds = hit.area.intersection(hit.clip);
        action.target_bounds = bounds.visible().then_some(bounds);
        if action.kind == ActionKind::Press
            && let Some(url) = &hit.link
        {
            action.value.clone_from(url);
        }
        response.actions.push(action);
    } else if event.gesture == Gesture::TAP && event.phase == GesturePhase::Ended {
        open_unhandled_link(hit, response);
    }
}

fn open_unhandled_link(hit: &Hit, response: &mut UiResponse) {
    if hit.action == 0
        && let Some(url) = hit.link.as_ref()
        && crate::navigation::deeplink::browser_url(url)
    {
        response.open_browser = Some(url.clone());
    }
}

fn raw_pointer(hit: &Hit, mut event: PointerEvent, response: &mut UiResponse) {
    if hit.pointer_action != 0 {
        event.position = hit.pointer_position(event.position);
        let mut action = pointer_action(hit.key, hit.pointer_action, event);
        action.target_bounds = Some(hit.area);
        response.actions.push(action);
    }
}
