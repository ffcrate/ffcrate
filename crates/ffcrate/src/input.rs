use alloc::vec::Vec;
use core::ops::BitOr;

use crate::{Action, ActionKind, Point};

/// Recognizers driven by one pointer stream.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gesture(pub(crate) u16);

impl Gesture {
    pub const NONE: Self = Self(0);
    pub const TAP: Self = Self(1);
    pub const LONG_PRESS: Self = Self(2);
    pub const PAN: Self = Self(4);
    pub const PINCH: Self = Self(8);
    pub const ROTATION: Self = Self(16);
    pub const FLING: Self = Self(32);
    pub const HOVER: Self = Self(64);
    pub const DOUBLE_TAP: Self = Self(128);
    /// Observe mouse-wheel or trackpad scroll deltas without replacing native scrolling.
    pub const WHEEL: Self = Self(256);
    /// Vertical wheel deltas while Control is held in a native desktop window.
    pub const WHEEL_ZOOM: Self = Self(512);

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

impl BitOr for Gesture {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GestureComposition {
    /// The first activated gesture wins. Transforms can claim a two-pointer stroke.
    #[default]
    Competing,
    Simultaneous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlingDirection {
    Any,
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GestureRange {
    pub min: f32,
    pub max: f32,
}

impl GestureRange {
    pub fn new(min: f32, max: f32) -> Self {
        Self {
            min: min.min(max),
            max: max.max(min),
        }
    }

    fn exceeded(self, value: f32) -> bool {
        value < self.min || value > self.max
    }
}

impl From<[f32; 2]> for GestureRange {
    fn from([min, max]: [f32; 2]) -> Self {
        Self::new(min, max)
    }
}

/// Set the gesture options you need and use the standard defaults for the rest.
///
/// ```
/// let pan = ffcrate::gesture_config! {
///     pan_activation_x: [-12.0, 12.0],
///     pan_failure_y: [-10.0, 10.0],
///     max_pointers: 1,
/// };
/// assert_eq!(pan.max_pointers, 1);
/// ```
#[macro_export]
macro_rules! gesture_config {
    (@range $value:expr) => {
        ::core::option::Option::Some($crate::GestureRange::from($value))
    };
    (@value pan_activation_x $value:expr) => { $crate::gesture_config!(@range $value) };
    (@value pan_activation_y $value:expr) => { $crate::gesture_config!(@range $value) };
    (@value pan_failure_x $value:expr) => { $crate::gesture_config!(@range $value) };
    (@value pan_failure_y $value:expr) => { $crate::gesture_config!(@range $value) };
    (@value $field:ident $value:expr) => { $value };
    ($($field:ident : $value:expr),* $(,)?) => {
        $crate::GestureConfig {
            $($field: $crate::gesture_config!(@value $field $value),)*
            ..<$crate::GestureConfig as ::core::default::Default>::default()
        }
    };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GestureConfig {
    pub slop: f32,
    pub pan_distance: f32,
    pub pan_activation_x: Option<GestureRange>,
    pub pan_activation_y: Option<GestureRange>,
    pub pan_failure_x: Option<GestureRange>,
    pub pan_failure_y: Option<GestureRange>,
    pub pan_min_velocity: f32,
    pub pan_delay_ms: u64,
    pub min_pointers: u8,
    pub max_pointers: u8,
    pub tap_count: u8,
    pub tap_max_ms: u64,
    pub tap_interval_ms: u64,
    pub long_press_ms: u64,
    pub cancel_outside: bool,
    pub fling_velocity: f32,
    pub fling_direction: FlingDirection,
    pub composition: GestureComposition,
}

impl Default for GestureConfig {
    fn default() -> Self {
        Self {
            slop: 6.0,
            pan_distance: 6.0,
            pan_activation_x: None,
            pan_activation_y: None,
            pan_failure_x: None,
            pan_failure_y: None,
            pan_min_velocity: 0.0,
            pan_delay_ms: 0,
            min_pointers: 1,
            max_pointers: 16,
            tap_count: 1,
            tap_max_ms: 350,
            tap_interval_ms: 280,
            long_press_ms: 480,
            cancel_outside: false,
            fling_velocity: 600.0,
            fling_direction: FlingDirection::Any,
            composition: GestureComposition::Competing,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerPhase {
    Down,
    Move,
    Up,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    pub id: u32,
    pub phase: PointerPhase,
    pub position: Point,
    pub milliseconds: u64,
}

impl PointerEvent {
    pub const fn new(id: u32, phase: PointerPhase, position: Point, milliseconds: u64) -> Self {
        Self {
            id,
            phase,
            position,
            milliseconds,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GesturePhase {
    Began,
    Changed,
    Ended,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GestureEvent {
    pub gesture: Gesture,
    pub phase: GesturePhase,
    pub position: Point,
    pub translation: Point,
    pub delta: Point,
    /// Points per second over the latest movement sample.
    pub velocity: Point,
    pub scale: f32,
    /// Angle in radians relative to the start of the transform.
    pub rotation: f32,
    pub pointers: u8,
}

impl GestureEvent {
    pub fn new(gesture: Gesture, phase: GesturePhase, position: Point) -> Self {
        Self {
            gesture,
            phase,
            position,
            translation: Point::default(),
            delta: Point::default(),
            velocity: Point::default(),
            scale: 1.0,
            rotation: 0.0,
            pointers: 0,
        }
    }
}

/// Associates one recognizer and phase with a scene action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GestureBinding {
    pub gesture: Gesture,
    pub phase: GesturePhase,
    pub action: u64,
}

pub(crate) fn gesture_action(
    key: u64,
    fallback: u64,
    item: Option<u64>,
    bindings: &[GestureBinding],
    event: GestureEvent,
) -> Option<Action> {
    let binding = bindings
        .iter()
        .find(|binding| binding.gesture == event.gesture && binding.phase == event.phase);
    let kind = match (event.gesture, event.phase) {
        (_, GesturePhase::Cancelled) => ActionKind::Cancel,
        (Gesture::TAP, GesturePhase::Ended) if item.is_some() => ActionKind::ItemPress,
        (Gesture::TAP, GesturePhase::Ended) => ActionKind::Press,
        (Gesture::LONG_PRESS, GesturePhase::Began) => ActionKind::LongPress,
        (Gesture::PAN, GesturePhase::Began) => ActionKind::PanStart,
        (Gesture::PAN, GesturePhase::Changed) => ActionKind::PanMove,
        (Gesture::PAN, GesturePhase::Ended) => ActionKind::PanEnd,
        (Gesture::PINCH, _) => ActionKind::Pinch,
        _ if binding.is_some() => ActionKind::Gesture,
        _ => return None,
    };
    let id = binding.map_or(fallback, |binding| binding.action);
    if id == 0 {
        return None;
    }
    let mut action = Action::new(key, id, kind);
    action.position = event.position;
    action.delta = event.translation;
    action.scale = event.scale;
    action.item = item;
    action.gesture = Some(event);
    Some(action)
}

pub(crate) fn pointer_action(key: u64, id: u64, event: PointerEvent) -> Action {
    let mut action = Action::new(key, id, ActionKind::Pointer);
    action.position = event.position;
    action.pointer = Some(event);
    action
}

#[derive(Clone, Copy)]
struct Contact {
    id: u32,
    position: Point,
}

struct Stroke {
    contacts: Vec<Contact>,
    start: Point,
    last: Point,
    started: u64,
    sample: u64,
    active: Gesture,
    moved: bool,
    pan_failed: bool,
    transform_start: Option<(f32, f32)>,
    velocity: Point,
}

impl Stroke {
    fn measure(&self, gesture: Gesture, phase: GesturePhase, delta: Point) -> GestureEvent {
        let position = centroid(&self.contacts);
        let (scale, rotation) = self.transform_start.zip(transform(&self.contacts)).map_or(
            (1.0, 0.0),
            |((distance, angle), (current, orientation))| {
                (
                    current / distance.max(1.0),
                    angle_delta(orientation - angle),
                )
            },
        );
        GestureEvent {
            gesture,
            phase,
            position,
            translation: position.delta(self.start),
            delta,
            velocity: self.velocity,
            scale,
            rotation,
            pointers: self.contacts.len() as u8,
        }
    }

    fn active_events(
        &self,
        phase: GesturePhase,
        delta: Point,
    ) -> impl Iterator<Item = GestureEvent> + '_ {
        [
            Gesture::PAN,
            Gesture::LONG_PRESS,
            Gesture::PINCH,
            Gesture::ROTATION,
        ]
        .into_iter()
        .filter(move |kind| self.active.contains(*kind))
        .map(move |kind| self.measure(kind, phase, delta))
    }
}

struct Taps {
    last: GestureEvent,
    at: u64,
    count: u8,
}

/// Pointer recognizer shared by native and web hosts. Use a monotonic clock for both events and ticks.
pub struct GestureDetector {
    gestures: Gesture,
    config: GestureConfig,
    stroke: Option<Stroke>,
    taps: Option<Taps>,
}

impl GestureDetector {
    pub fn new(gestures: Gesture) -> Self {
        Self::configured(gestures, GestureConfig::default())
    }

    pub fn configured(gestures: Gesture, config: GestureConfig) -> Self {
        Self {
            gestures,
            config,
            stroke: None,
            taps: None,
        }
    }

    pub fn slop(mut self, points: f32) -> Self {
        self.config.slop = points.max(1.0);
        self.config.pan_distance = self.config.slop;
        self
    }

    pub fn long_press_after(mut self, ms: u64) -> Self {
        self.config.long_press_ms = ms;
        self
    }

    pub fn is_pressed(&self) -> bool {
        self.stroke.as_ref().is_some_and(|stroke| !stroke.moved)
    }

    pub fn is_active(&self) -> bool {
        self.stroke.is_some()
    }

    pub fn waiting_for_tap(&self) -> bool {
        self.taps.is_some()
    }

    pub(crate) fn pan_yields_to_scroll(&self, translation: Point) -> bool {
        self.stroke.as_ref().is_some_and(|stroke| {
            !stroke.active.contains(Gesture::PAN)
                && (stroke.pan_failed || pan_outside(&self.config, translation))
        })
    }

    pub fn pointer(&mut self, event: PointerEvent, inside: bool) -> Vec<GestureEvent> {
        let mut messages: Vec<_> = self.expire_taps(event.milliseconds).into_iter().collect();
        if event.phase == PointerPhase::Down {
            self.down(event, inside, &mut messages);
            return messages;
        }
        let Some(stroke) = self.stroke.as_mut() else {
            return messages;
        };
        let Some(index) = stroke
            .contacts
            .iter()
            .position(|contact| contact.id == event.id)
        else {
            return messages;
        };
        let config = &self.config;
        if event.phase == PointerPhase::Cancel || (config.cancel_outside && !inside) {
            messages.extend(stroke.active_events(GesturePhase::Cancelled, Point::default()));
            self.stroke = None;
            self.taps = None;
            return messages;
        }
        stroke.contacts[index].position = event.position;
        let position = centroid(&stroke.contacts);
        let delta = position.delta(stroke.last);
        let elapsed = event.milliseconds.saturating_sub(stroke.sample);
        if (delta.x != 0.0 || delta.y != 0.0) && elapsed > 0 {
            let rate = 1000.0 / elapsed as f32;
            stroke.velocity = Point::new(delta.x * rate, delta.y * rate);
            stroke.sample = event.milliseconds;
        } else if elapsed > 100 {
            stroke.velocity = Point::default();
        }
        stroke.last = position;
        let movement = position.delta(stroke.start);
        let distance = position.distance(stroke.start);
        stroke.moved |= distance > config.slop.max(0.0);
        match event.phase {
            PointerPhase::Move => {
                let simultaneous = config.composition == GestureComposition::Simultaneous;
                if stroke.active.contains(Gesture::LONG_PRESS) && stroke.moved {
                    messages.push(stroke.measure(
                        Gesture::LONG_PRESS,
                        GesturePhase::Cancelled,
                        delta,
                    ));
                    stroke.active.0 &= !Gesture::LONG_PRESS.0;
                    stroke.pan_failed |= !simultaneous;
                }
                messages.extend(stroke.active_events(GesturePhase::Changed, delta));
                if self.gestures.contains(Gesture::PAN)
                    && !stroke.active.contains(Gesture::PAN)
                    && (stroke.active == Gesture::NONE || simultaneous)
                {
                    let delay =
                        event.milliseconds.saturating_sub(stroke.started) < config.pan_delay_ms;
                    stroke.pan_failed |= (delay && stroke.moved) || pan_outside(config, movement);
                    let active_x = config
                        .pan_activation_x
                        .is_some_and(|range| range.exceeded(movement.x));
                    let active_y = config
                        .pan_activation_y
                        .is_some_and(|range| range.exceeded(movement.y));
                    let within_distance = distance >= config.pan_distance.max(0.0);
                    let within_velocity = stroke.velocity.distance(Point::default())
                        >= config.pan_min_velocity.max(0.0);
                    let pointers = (stroke.contacts.len() as u8) >= config.min_pointers.max(1);
                    if !stroke.pan_failed
                        && !delay
                        && within_distance
                        && within_velocity
                        && pointers
                        && (active_x
                            || active_y
                            || (config.pan_activation_x.is_none()
                                && config.pan_activation_y.is_none()))
                    {
                        stroke.active = stroke.active | Gesture::PAN;
                        messages.push(stroke.measure(Gesture::PAN, GesturePhase::Began, delta));
                    }
                }
            }
            PointerPhase::Up => {
                if stroke.contacts.len() > 1 {
                    let end_transform = index < 2;
                    let end_pan = (stroke.contacts.len() as u8) <= config.min_pointers.max(1);
                    for kind in [Gesture::PINCH, Gesture::ROTATION, Gesture::PAN] {
                        if stroke.active.contains(kind)
                            && (if kind == Gesture::PAN {
                                end_pan
                            } else {
                                end_transform
                            })
                        {
                            messages.push(stroke.measure(kind, GesturePhase::Ended, delta));
                            stroke.active.0 &= !kind.0;
                        }
                    }
                    stroke.contacts.remove(index);
                    let next = centroid(&stroke.contacts);
                    let offset = next.delta(position);
                    stroke.start = Point::new(stroke.start.x + offset.x, stroke.start.y + offset.y);
                    stroke.last = next;
                    if end_transform {
                        start_transform(stroke, self.gestures, &mut messages);
                    }
                    return messages;
                }
                messages.extend(stroke.active_events(GesturePhase::Ended, delta));
                if self.gestures.contains(Gesture::FLING)
                    && !stroke.pan_failed
                    && stroke.moved
                    && (stroke.active == Gesture::NONE
                        || config.composition == GestureComposition::Simultaneous)
                    && fling_matches(stroke.velocity, config)
                {
                    messages.push(stroke.measure(Gesture::FLING, GesturePhase::Ended, delta));
                }
                let tap = (stroke.active == Gesture::NONE
                    && !stroke.moved
                    && inside
                    && event.milliseconds.saturating_sub(stroke.started) <= config.tap_max_ms
                    && self.gestures.intersects(Gesture::TAP | Gesture::DOUBLE_TAP))
                .then(|| stroke.measure(Gesture::TAP, GesturePhase::Ended, delta));
                self.stroke = None;
                if let Some(tap) = tap {
                    self.tap(tap, event.milliseconds, &mut messages);
                } else {
                    messages.extend(self.expire_taps(event.milliseconds));
                }
            }
            PointerPhase::Cancel | PointerPhase::Down => unreachable!(),
        }
        messages
    }

    fn down(&mut self, event: PointerEvent, inside: bool, messages: &mut Vec<GestureEvent>) {
        if !inside {
            return;
        }
        let contact = Contact {
            id: event.id,
            position: event.position,
        };
        let Some(stroke) = &mut self.stroke else {
            self.stroke = Some(Stroke {
                contacts: alloc::vec![contact],
                start: event.position,
                last: event.position,
                started: event.milliseconds,
                sample: event.milliseconds,
                active: Gesture::NONE,
                moved: false,
                pan_failed: false,
                transform_start: None,
                velocity: Point::default(),
            });
            return;
        };
        if stroke.contacts.iter().any(|finger| finger.id == event.id) {
            return;
        }
        if stroke.contacts.len() >= usize::from(self.config.max_pointers.clamp(1, 16)) {
            messages.extend(stroke.active_events(GesturePhase::Cancelled, Point::default()));
            self.stroke = None;
            self.taps = None;
            return;
        }
        stroke.contacts.push(contact);
        let next = centroid(&stroke.contacts);
        let offset = next.delta(stroke.last);
        stroke.start = Point::new(stroke.start.x + offset.x, stroke.start.y + offset.y);
        stroke.last = next;
        stroke.moved = true;
        if stroke.contacts.len() == 2
            && self.gestures.intersects(Gesture::PINCH | Gesture::ROTATION)
        {
            if self.config.composition == GestureComposition::Competing {
                messages.extend(stroke.active_events(GesturePhase::Cancelled, Point::default()));
                stroke.active = Gesture::NONE;
            }
            start_transform(stroke, self.gestures, messages);
        }
    }

    fn tap(&mut self, mut event: GestureEvent, at: u64, messages: &mut Vec<GestureEvent>) {
        let count = if let Some(taps) = self.taps.take() {
            if taps.last.position.distance(event.position) <= self.config.slop.max(1.0) * 2.0 {
                taps.count.saturating_add(1)
            } else {
                if self.gestures.contains(Gesture::TAP)
                    && taps.count == self.config.tap_count.max(1)
                {
                    messages.push(taps.last);
                }
                1
            }
        } else {
            1
        };
        let single = self.gestures.contains(Gesture::TAP);
        if count == 2 && self.gestures.contains(Gesture::DOUBLE_TAP) {
            event.gesture = Gesture::DOUBLE_TAP;
            messages.push(event);
        } else if single
            && count == self.config.tap_count.max(1)
            && !(count == 1 && self.gestures.contains(Gesture::DOUBLE_TAP))
        {
            messages.push(event);
        } else if count < self.config.tap_count.max(2) {
            self.taps = Some(Taps {
                last: event,
                at,
                count,
            });
        }
    }

    fn expire_taps(&mut self, milliseconds: u64) -> Option<GestureEvent> {
        let taps = self.taps.as_ref()?;
        let deadline = taps.at.saturating_add(self.config.tap_interval_ms);
        let next_in_progress = self.stroke.as_ref().is_some_and(|stroke| {
            stroke.started < deadline
                && milliseconds.saturating_sub(stroke.started) <= self.config.tap_max_ms
        });
        if milliseconds < deadline || next_in_progress {
            return None;
        }
        let taps = self.taps.take()?;
        (self.gestures.contains(Gesture::TAP) && taps.count == self.config.tap_count.max(1))
            .then_some(taps.last)
    }

    pub fn tick(&mut self, milliseconds: u64, inside: bool) -> Option<GestureEvent> {
        if let Some(event) = self.expire_taps(milliseconds) {
            return Some(event);
        }
        let stroke = self.stroke.as_mut()?;
        if self.gestures.contains(Gesture::LONG_PRESS)
            && stroke.active == Gesture::NONE
            && !stroke.moved
            && inside
            && milliseconds.saturating_sub(stroke.started) >= self.config.long_press_ms
        {
            stroke.active = Gesture::LONG_PRESS;
            Some(stroke.measure(Gesture::LONG_PRESS, GesturePhase::Began, Point::default()))
        } else {
            None
        }
    }

    pub fn cancel_all(&mut self) -> Vec<GestureEvent> {
        self.taps = None;
        self.stroke.take().map_or_else(Vec::new, |stroke| {
            stroke
                .active_events(GesturePhase::Cancelled, Point::default())
                .collect()
        })
    }

    pub fn cancel(&mut self) -> Option<GestureEvent> {
        self.cancel_all().into_iter().next()
    }
}

fn centroid(contacts: &[Contact]) -> Point {
    let sum = contacts.iter().fold(Point::default(), |sum, contact| {
        Point::new(sum.x + contact.position.x, sum.y + contact.position.y)
    });
    let count = contacts.len() as f32;
    Point::new(sum.x / count, sum.y / count)
}

fn pan_outside(config: &GestureConfig, translation: Point) -> bool {
    config
        .pan_failure_x
        .is_some_and(|range| range.exceeded(translation.x))
        || config
            .pan_failure_y
            .is_some_and(|range| range.exceeded(translation.y))
}

fn transform(contacts: &[Contact]) -> Option<(f32, f32)> {
    let [a, b, ..] = contacts else {
        return None;
    };
    let delta = b.position.delta(a.position);
    // Bounded atan2 approximation available on no_std targets.
    let angle = if delta.x == 0.0 && delta.y == 0.0 {
        0.0
    } else {
        let x = delta.x;
        let y = delta.y.abs();
        let (base, ratio) = if x >= 0.0 {
            (core::f32::consts::FRAC_PI_4, (x - y) / (x + y))
        } else {
            (3.0 * core::f32::consts::FRAC_PI_4, (x + y) / (y - x))
        };
        let radians = base + (0.1963 * ratio * ratio - 0.9817) * ratio;
        if delta.y < 0.0 { -radians } else { radians }
    };
    Some((a.position.distance(b.position), angle))
}

fn angle_delta(angle: f32) -> f32 {
    let pi = core::f32::consts::PI;
    if angle > pi {
        angle - 2.0 * pi
    } else if angle < -pi {
        angle + 2.0 * pi
    } else {
        angle
    }
}

fn start_transform(stroke: &mut Stroke, gestures: Gesture, messages: &mut Vec<GestureEvent>) {
    stroke.transform_start = transform(&stroke.contacts);
    if stroke.transform_start.is_none() {
        return;
    }
    for kind in [Gesture::PINCH, Gesture::ROTATION] {
        if gestures.contains(kind) && !stroke.active.contains(kind) {
            stroke.active = stroke.active | kind;
            messages.push(stroke.measure(kind, GesturePhase::Began, Point::default()));
        }
    }
}

fn fling_matches(speed: Point, config: &GestureConfig) -> bool {
    let horizontal = speed.x.abs() >= speed.y.abs();
    let directed = match config.fling_direction {
        FlingDirection::Any => true,
        FlingDirection::Left => horizontal && speed.x < 0.0,
        FlingDirection::Right => horizontal && speed.x > 0.0,
        FlingDirection::Up => !horizontal && speed.y < 0.0,
        FlingDirection::Down => !horizontal && speed.y > 0.0,
    };
    directed && speed.distance(Point::default()) >= config.fling_velocity.max(0.0)
}
