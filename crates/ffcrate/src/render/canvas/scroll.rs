use crate::{
    Affine, Axis, Canvas, Color, ColorRole, ColorToken, GradientPaint, GradientStop,
    KeyboardLiftBehavior, Point, Rect, Theme,
};
use core::f32::consts::{E, LN_2, LOG2_E};

/// The pointer-driven scrolling behavior of a Canvas host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollPhysics {
    #[default]
    Direct,
    Ios,
    Android,
}

impl ScrollPhysics {
    pub(super) fn slop(self) -> f32 {
        match self {
            Self::Direct | Self::Ios => 6.0,
            Self::Android => 8.0,
        }
    }
}

/// Visibility of a scroll view's scrollbar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollbarVisibility {
    #[default]
    Auto,
    /// Keep the track visible and reserve a gutter beside the content.
    Always,
}

/// A scroll hint painted only where the viewport has more content in that direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollEdgeFade {
    pub(crate) start: f32,
    pub(crate) end: f32,
    pub(crate) color: ColorToken,
}

impl ScrollEdgeFade {
    pub fn new(length: f32) -> Self {
        let length = Self::length(length);
        Self {
            start: length,
            end: length,
            color: ColorToken::Role(ColorRole::Background),
        }
    }

    pub fn start(mut self, length: f32) -> Self {
        self.start = Self::length(length);
        self
    }

    pub fn end(mut self, length: f32) -> Self {
        self.end = Self::length(length);
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = ColorToken::Solid(color);
        self
    }

    pub fn color_role(mut self, role: ColorRole) -> Self {
        self.color = ColorToken::Role(role);
        self
    }

    fn length(value: f32) -> f32 {
        if value.is_finite() {
            value.max(0.0)
        } else {
            0.0
        }
    }

    pub(super) fn paint(
        self,
        viewport: Rect,
        axis: Axis,
        rtl: bool,
        offset: f32,
        maximum: f32,
        theme: Theme,
        canvas: &mut dyn Canvas,
    ) {
        let extent = axis_value(axis, Point::new(viewport.width, viewport.height));
        let color = self.color.resolve(theme);
        let stops = [
            GradientStop::new(0.0, color),
            GradientStop::new(1.0, color.with_alpha(0)),
        ];
        let reversed = axis == Axis::Horizontal && rtl;
        for (length, distance, at_start) in [
            (self.start, offset, true),
            (self.end, maximum - offset, false),
        ] {
            let length = length.min(extent / 2.0);
            if length <= 0.0 || distance <= 0.5 {
                continue;
            }
            let leading = at_start != reversed;
            let (area, end) = match axis {
                Axis::Vertical => (
                    Rect::new(
                        viewport.x,
                        if leading {
                            viewport.y
                        } else {
                            viewport.y + viewport.height - length
                        },
                        viewport.width,
                        length,
                    ),
                    Point::new(0.0, 1.0),
                ),
                Axis::Horizontal => (
                    Rect::new(
                        if leading {
                            viewport.x
                        } else {
                            viewport.x + viewport.width - length
                        },
                        viewport.y,
                        length,
                        viewport.height,
                    ),
                    Point::new(1.0, 0.0),
                ),
            };
            let zero = Point::default();
            let (start, end) = if leading { (zero, end) } else { (end, zero) };
            canvas.linear_gradient(
                area,
                0.0,
                GradientPaint {
                    start,
                    end,
                    stops: &stops,
                    opacity: (distance / length).min(1.0),
                },
            );
        }
    }
}

const TRACK_WIDTH: f32 = 18.0;

impl ScrollbarVisibility {
    /// Width or height reserved for an always-visible track in logical points.
    pub fn reserved_space(self) -> f32 {
        if self == Self::Always {
            TRACK_WIDTH
        } else {
            0.0
        }
    }

    pub(super) fn content_bounds(self, mut bounds: Rect, axis: Axis, rtl: bool) -> Rect {
        let gutter = self.reserved_space();
        match axis {
            Axis::Vertical => {
                let width = bounds.width.min(gutter);
                bounds.width -= width;
                if rtl {
                    bounds.x += width;
                }
            }
            Axis::Horizontal => bounds.height -= bounds.height.min(gutter),
        }
        bounds
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Bounds {
    pub max: f32,
    pub extent: f32,
}

#[derive(Default)]
pub(super) struct Position {
    pub offset: f32,
    edge: f32,
    motion: Option<Motion>,
    last_activity: Option<u64>,
    snap_travel: f32,
    snap_at: Option<u64>,
    reduced_motion: bool,
    chat_bounds: Option<Bounds>,
}

pub(super) const CHAT_END_DISTANCE: f32 = 24.0;
const INDICATOR_HOLD: u64 = 500;
const INDICATOR_FADE: u64 = 250;
const SNAP_IDLE_MS: u64 = 135;
const SNAP_DURATION_MS: u64 = 210;

/// Geometry is logical and is shared by painting, hit testing, and dragging.
#[derive(Clone, Copy)]
pub(super) struct Scrollbar {
    pub track: Rect,
    pub thumb: Rect,
    pub travel: f32,
    pub always: bool,
    axis: Axis,
}

impl Scrollbar {
    pub fn new(
        viewport: Rect,
        axis: Axis,
        length: f32,
        fraction: f32,
        rubber: f32,
        rtl: bool,
        visibility: ScrollbarVisibility,
    ) -> Option<Self> {
        let extent = match axis {
            Axis::Vertical => viewport.height,
            Axis::Horizontal => viewport.width,
        };
        let always = visibility == ScrollbarVisibility::Always;
        if extent <= 0.0 || (!always && length <= extent) {
            return None;
        }
        let inset = 2.0_f32.min(extent * 0.1);
        let length_on_track = extent - inset * 2.0;
        let normal_thumb = (length_on_track * extent / length.max(extent))
            .clamp(24.0_f32.min(length_on_track), length_on_track);
        let thumb_length = (normal_thumb - rubber.abs() * 0.5).max(12.0_f32.min(normal_thumb));
        let reversed = rtl && axis == Axis::Horizontal;
        let fraction = if reversed { 1.0 - fraction } else { fraction };
        let start = (length_on_track - thumb_length) * fraction;
        let track = match axis {
            Axis::Vertical => {
                let width = viewport.width.min(TRACK_WIDTH);
                let x = if rtl {
                    viewport.x
                } else {
                    viewport.x + viewport.width - width
                };
                Rect::new(x, viewport.y + inset, width, length_on_track)
            }
            Axis::Horizontal => {
                let height = viewport.height.min(TRACK_WIDTH);
                Rect::new(
                    viewport.x + inset,
                    viewport.y + viewport.height - height,
                    length_on_track,
                    height,
                )
            }
        };
        let thumb = match axis {
            Axis::Vertical => Rect::new(track.x, track.y + start, track.width, thumb_length),
            Axis::Horizontal => Rect::new(track.x + start, track.y, thumb_length, track.height),
        };
        Some(Self {
            track,
            thumb,
            travel: length_on_track - normal_thumb,
            always,
            axis,
        })
    }

    pub fn transform(&mut self, transform: Affine) {
        let previous = self.track;
        self.track = transform.bounds(self.track);
        self.thumb = transform.bounds(self.thumb);
        self.travel *= match self.axis {
            Axis::Vertical => self.track.height / previous.height,
            Axis::Horizontal => self.track.width / previous.width,
        };
    }

    pub fn paint(self, theme: Theme, opacity: f32, expanded: bool, canvas: &mut dyn Canvas) {
        if opacity <= 0.0 {
            return;
        }
        let tint = ColorRole::Text.resolve(theme);
        if expanded || self.always {
            self.paint_strip(self.track, 11.0, tint.with_alpha(20), canvas);
        }
        self.paint_strip(
            self.thumb,
            if expanded { 8.0 } else { 5.0 },
            tint.with_alpha((opacity * if expanded { 145.0 } else { 104.0 }) as u8),
            canvas,
        );
    }

    fn paint_strip(self, mut rect: Rect, width: f32, color: Color, canvas: &mut dyn Canvas) {
        match self.axis {
            Axis::Vertical => {
                let thickness = width.min(rect.width);
                rect.x += (rect.width - thickness) * 0.5;
                rect.width = thickness;
            }
            Axis::Horizontal => {
                let thickness = width.min(rect.height);
                rect.y += (rect.height - thickness) * 0.5;
                rect.height = thickness;
            }
        }
        canvas.fill(rect, color, width / 2.0);
    }
}

impl Position {
    pub(super) fn frozen(&self) -> Self {
        Self {
            offset: self.offset,
            last_activity: self.last_activity,
            chat_bounds: self.chat_bounds,
            ..Self::default()
        }
    }

    pub fn anchor_chat(&mut self, bounds: Bounds, behavior: KeyboardLiftBehavior) {
        let previous = self.chat_bounds.replace(bounds);
        if previous == Some(bounds) {
            return;
        }
        let target = previous.map_or(bounds.max, |previous| {
            let distance = (previous.max - self.offset).max(0.0);
            if distance <= CHAT_END_DISTANCE {
                bounds.max - distance
            } else if behavior == KeyboardLiftBehavior::Always {
                self.offset + previous.extent - bounds.extent
            } else {
                self.offset
            }
        });
        let target = target.clamp(0.0, bounds.max);
        if target != self.offset {
            self.stop();
            self.offset = target;
        }
    }

    pub fn stop(&mut self) -> bool {
        let changed = self.edge != 0.0 || self.motion.is_some();
        self.motion = None;
        self.edge = 0.0;
        self.snap_at = None;
        changed
    }

    pub fn catch(&mut self, now: u64) -> bool {
        let awaiting_snap = self.snap_at.take().is_some();
        let moving = self.motion.take().is_some() || awaiting_snap || self.edge != 0.0;
        if moving {
            self.last_activity = Some(now);
        }
        moving
    }

    pub fn fit(&mut self, bounds: Bounds) {
        let previous = self.offset;
        self.offset = self.offset.clamp(0.0, bounds.max);
        if bounds.max <= 0.0
            || previous != self.offset
            || (self.edge < 0.0 && self.offset > 0.0)
            || (self.edge > 0.0 && self.offset < bounds.max)
        {
            self.stop();
        }
    }

    pub fn shift(&mut self, delta: f32, bounds: Bounds, now: u64) -> bool {
        let stopped = self.stop();
        let moved = self.drag(delta, bounds, ScrollPhysics::Direct, now);
        self.schedule_snap(now);
        moved || stopped
    }

    pub fn reveal(&mut self, now: u64) {
        self.last_activity = Some(now);
    }

    pub fn drag(&mut self, delta: f32, bounds: Bounds, profile: ScrollPhysics, now: u64) -> bool {
        self.snap_at = None;
        if !delta.is_finite() {
            return false;
        }
        let previous = (self.offset, self.edge);
        self.locate(self.offset + self.edge + delta, bounds, profile);
        let changed = previous != (self.offset, self.edge);
        if changed {
            self.reveal(now);
        }
        changed
    }

    fn locate(&mut self, position: f32, bounds: Bounds, profile: ScrollPhysics) {
        self.offset = position.clamp(0.0, bounds.max);
        let range = match profile {
            ScrollPhysics::Direct => 0.0,
            ScrollPhysics::Ios => bounds.extent * 4.0,
            ScrollPhysics::Android => bounds.extent,
        };
        self.edge = (position - self.offset).clamp(-range, range);
    }

    pub fn release(&mut self, speed: f32, profile: ScrollPhysics, now: u64) {
        let speed = if speed.is_finite() { speed } else { 0.0 };
        if self.begin_snap(speed, now) {
            return;
        }
        if profile == ScrollPhysics::Direct {
            self.stop();
            return;
        }
        let coast = Coast::new(self.offset + self.edge, speed, profile, now);
        let in_bounds = self.edge == 0.0;
        let escapes_stretch = profile == ScrollPhysics::Android
            && coast.is_some_and(|coast| {
                self.edge * speed < 0.0 && coast.distance().abs() > self.edge.abs()
            });
        self.motion = if in_bounds || escapes_stretch {
            coast.map(Motion::Coast)
        } else {
            let speed = if profile == ScrollPhysics::Android && speed * self.edge > 0.0 {
                speed.clamp(-8_000.0, 8_000.0) * 13.0
            } else {
                speed.clamp(-8_000.0, 8_000.0)
            };
            Some(Motion::Spring(Spring::new(self.edge, speed, now)))
        };
    }

    pub fn set_snap(&mut self, travel: f32, reduced_motion: bool) {
        self.snap_travel = travel;
        self.reduced_motion = reduced_motion;
        if travel <= 0.0 {
            self.snap_at = None;
            if matches!(self.motion, Some(Motion::Snap { .. })) {
                self.motion = None;
            }
        }
    }

    pub fn rebase_reveal(&mut self, previous: f32, travel: f32, now: u64) {
        let target = match self.motion {
            Some(Motion::Snap { to, .. }) => Some(if to > 0.0 { travel } else { 0.0 }),
            _ => None,
        };
        self.offset = crate::AdaptiveLayout::rebase_scroll(self.offset, previous, travel);
        self.stop();
        if let Some(target) = target {
            self.snap_to(target, now);
        } else {
            self.schedule_snap(now);
        }
    }

    pub fn schedule_snap(&mut self, now: u64) {
        self.snap_at = self
            .snap_target(0.0)
            .map(|_| now.saturating_add(SNAP_IDLE_MS));
    }

    fn snap_target(&self, speed: f32) -> Option<f32> {
        let travel = self.snap_travel;
        (self.offset > 0.0 && self.offset < travel).then(|| {
            if self.offset + speed * 0.12 >= travel / 2.0 {
                travel
            } else {
                0.0
            }
        })
    }

    fn begin_snap(&mut self, speed: f32, now: u64) -> bool {
        let Some(to) = self.snap_target(speed) else {
            return false;
        };
        self.snap_to(to, now);
        true
    }

    fn snap_to(&mut self, to: f32, now: u64) {
        self.edge = 0.0;
        if self.reduced_motion {
            self.offset = to;
            self.motion = None;
        } else {
            self.motion = Some(Motion::Snap {
                from: self.offset,
                to,
                started: now,
            });
        }
    }

    pub fn animating(&self) -> bool {
        self.motion.is_some() || self.snap_at.is_some()
    }

    pub fn tick(&mut self, profile: ScrollPhysics, bounds: Bounds, now: u64) -> bool {
        let previous = (self.offset, self.edge);
        if let Some(due) = self.snap_at.filter(|due| *due <= now) {
            self.snap_at = None;
            self.begin_snap(0.0, due);
        }
        let Some(motion) = self.motion.take() else {
            return previous != (self.offset, self.edge);
        };
        self.motion = match motion {
            Motion::Snap { from, to, started } => {
                let elapsed = now.saturating_sub(started);
                if elapsed >= SNAP_DURATION_MS {
                    self.offset = to.min(bounds.max);
                    None
                } else {
                    let progress =
                        crate::Easing::EaseOut.sample(elapsed as f32 / SNAP_DURATION_MS as f32);
                    self.offset = (from + (to - from) * progress).min(bounds.max);
                    Some(motion)
                }
            }
            Motion::Coast(coast) => {
                let elapsed = now.saturating_sub(coast.started) as f32;
                let (distance, _, done) = coast.sample(elapsed);
                let next = coast.origin + distance;
                self.locate(next, bounds, profile);
                if self.edge * coast.speed > 0.0 {
                    let (at_edge, impact) = coast.impact(self.offset - coast.origin, elapsed);
                    let speed = if profile == ScrollPhysics::Android {
                        impact * 13.0
                    } else {
                        impact
                    };
                    let mut spring = Spring::new(
                        self.edge,
                        speed,
                        coast.started.saturating_add(at_edge as u64),
                    );
                    self.edge = 0.0;
                    spring
                        .step(&mut self.edge, bounds, profile, now)
                        .then_some(Motion::Spring(spring))
                } else {
                    (!done).then_some(Motion::Coast(coast))
                }
            }
            Motion::Spring(mut spring) => spring
                .step(&mut self.edge, bounds, profile, now)
                .then_some(Motion::Spring(spring)),
        };
        if self.motion.is_none() {
            self.edge = 0.0;
            self.begin_snap(0.0, now);
        }
        let changed = previous != (self.offset, self.edge);
        if changed {
            self.last_activity = Some(now);
        }
        changed
    }

    pub fn translation(&self, profile: ScrollPhysics, extent: f32) -> f32 {
        if profile != ScrollPhysics::Ios || extent <= 0.0 {
            return 0.0;
        }
        let stretch = 0.55 * self.edge.abs();
        self.edge.signum() * extent * stretch / (extent + stretch)
    }

    pub fn stretch(&self, profile: ScrollPhysics, extent: f32) -> f32 {
        if profile != ScrollPhysics::Android || extent <= 0.0 {
            return 0.0;
        }
        let pull = (self.edge.abs() / extent).min(1.0);
        let stretch = 0.016 * (pull + 1.0 - exp(-E * pull / 0.33));
        self.edge.signum() * stretch
    }

    pub fn indicator(&self, now: u64) -> f32 {
        self.last_activity.map_or(0.0, |last| {
            let fade = now.saturating_sub(last).saturating_sub(INDICATOR_HOLD);
            1.0 - (fade.min(INDICATOR_FADE) as f32 / INDICATOR_FADE as f32)
        })
    }
}

enum Motion {
    Coast(Coast),
    Spring(Spring),
    Snap { from: f32, to: f32, started: u64 },
}

#[derive(Clone, Copy)]
struct Coast {
    origin: f32,
    speed: f32,
    started: u64,
    duration: f32,
    curve: Curve,
}

#[derive(Clone, Copy)]
enum Curve {
    Exponential,
    Spline { distance: f32 },
}

// UIScrollView's normal rate, applied per millisecond, and its projection.
const IOS_DECAY: f32 = 0.998;
const IOS_EXPONENT: f32 = -0.002_002;
const IOS_PROJECTION: f32 = IOS_DECAY / ((1.0 - IOS_DECAY) * 1_000.0);
const ANDROID_INFLEXION: f32 = 0.35;
const ANDROID_FRICTION: f32 = 0.015 * 9.80665 * 39.37 * 160.0 * 0.84;
const ANDROID_DECELERATION: f32 = 2.358_201_7; // ln(0.78) / ln(0.9)

impl Coast {
    fn new(origin: f32, speed: f32, profile: ScrollPhysics, started: u64) -> Option<Self> {
        let speed = speed.clamp(-8_000.0, 8_000.0);
        let (duration, curve) = match profile {
            ScrollPhysics::Ios if speed.abs() >= 30.0 => {
                (ln(1.0 / speed.abs()) / IOS_EXPONENT, Curve::Exponential)
            }
            ScrollPhysics::Android if speed.abs() >= 50.0 => {
                let ratio = ANDROID_INFLEXION * speed.abs() / ANDROID_FRICTION;
                let duration = 1_000.0 * exp(ln(ratio) / (ANDROID_DECELERATION - 1.0));
                let distance = ANDROID_INFLEXION * speed * duration / 1_000.0;
                (duration, Curve::Spline { distance })
            }
            _ => return None,
        };
        Some(Self {
            origin,
            speed,
            started,
            duration,
            curve,
        })
    }

    fn distance(self) -> f32 {
        match self.curve {
            Curve::Exponential => self.speed * IOS_PROJECTION,
            Curve::Spline { distance } => distance,
        }
    }

    fn sample(self, elapsed: f32) -> (f32, f32, bool) {
        if elapsed >= self.duration {
            return (self.distance(), 0.0, true);
        }
        match self.curve {
            Curve::Exponential => {
                let remaining = exp(elapsed * IOS_EXPONENT);
                (
                    self.distance() * (1.0 - remaining),
                    self.speed * remaining,
                    false,
                )
            }
            Curve::Spline { distance } => {
                let t = parameter_for(elapsed / self.duration, SPLINE_TIME);
                let distance_at_t = bezier(t, SPLINE_DISTANCE);
                let rate = slope(t, SPLINE_DISTANCE) / slope(t, SPLINE_TIME);
                (
                    distance * distance_at_t,
                    1_000.0 * distance * rate / self.duration,
                    false,
                )
            }
        }
    }

    fn impact(self, distance: f32, elapsed: f32) -> (f32, f32) {
        let fraction = (distance / self.distance()).clamp(0.0, 0.999_999);
        let time = match self.curve {
            Curve::Exponential => ln(1.0 - fraction) / IOS_EXPONENT,
            Curve::Spline { .. } => {
                let t = parameter_for(fraction, SPLINE_DISTANCE);
                bezier(t, SPLINE_TIME) * self.duration
            }
        }
        .min(elapsed);
        (time, self.sample(time).1)
    }
}

// Android's OverScroller models both elapsed time and displacement as cubic
// Béziers. Solve the curve directly in logical dp instead of tabulating pixels.
const SPLINE_TIME: [f32; 2] = [0.5 * ANDROID_INFLEXION, ANDROID_INFLEXION];
const SPLINE_DISTANCE: [f32; 2] = [0.5, 1.0];

fn bezier(t: f32, [first, second]: [f32; 2]) -> f32 {
    let u = 1.0 - t;
    t * (3.0 * u * (u * first + t * second) + t * t)
}

fn slope(t: f32, [first, second]: [f32; 2]) -> f32 {
    let u = 1.0 - t;
    3.0 * (u * u * first + 2.0 * u * t * (second - first) + t * t * (1.0 - second))
}

fn parameter_for(fraction: f32, controls: [f32; 2]) -> f32 {
    if fraction <= 0.0 {
        return 0.0;
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..18 {
        let t = (low + high) * 0.5;
        if bezier(t, controls) < fraction {
            low = t;
        } else {
            high = t;
        }
    }
    (low + high) * 0.5
}

struct Spring {
    direction: f32,
    velocity: f32,
    last: u64,
}

impl Spring {
    fn new(edge: f32, velocity: f32, now: u64) -> Self {
        Self {
            direction: edge.signum(),
            velocity,
            last: now,
        }
    }

    fn step(&mut self, edge: &mut f32, bounds: Bounds, profile: ScrollPhysics, now: u64) -> bool {
        let (frequency, damping, limit) = if profile == ScrollPhysics::Android {
            (24.657, 0.98, bounds.extent)
        } else {
            (17.0, 1.0, bounds.extent * 4.0)
        };
        // Fixed millisecond steps keep the rebound independent of refresh rate.
        let steps = now.saturating_sub(self.last).min(1_200);
        self.last = now;
        for _ in 0..steps {
            self.velocity -=
                (frequency * frequency * *edge + 2.0 * damping * frequency * self.velocity) * 0.001;
            *edge += self.velocity * 0.001;
            if *edge * self.direction < 0.0 || (edge.abs() < 0.2 && self.velocity.abs() < 4.0) {
                return false;
            }
            if edge.abs() > limit {
                *edge = limit * self.direction;
                self.velocity = 0.0;
            }
        }
        true
    }
}

// The range-reduced functions below cover the bounded scroll formulas on
// targets that build the core without std.
fn exp(value: f32) -> f32 {
    let integral = (value * LOG2_E + value.signum() * 0.5) as i32;
    let x = value - integral as f32 * LN_2;
    let scale = f32::from_bits(((integral + 127).clamp(0, 254) as u32) << 23);
    scale
        * (1.0
            + x * (1.0
                + x * (0.5 + x * (1.0 / 6.0 + x * (1.0 / 24.0 + x * (1.0 / 120.0 + x / 720.0))))))
}

fn ln(value: f32) -> f32 {
    let bits = value.to_bits();
    let integral = (bits >> 23) as i32 - 127;
    let mantissa = f32::from_bits((bits & 0x7f_ffff) | 1.0_f32.to_bits());
    let x = (mantissa - 1.0) / (mantissa + 1.0);
    let square = x * x;
    integral as f32 * LN_2
        + 2.0
            * x
            * (1.0
                + square
                    * (1.0 / 3.0
                        + square
                            * (1.0 / 5.0
                                + square * (1.0 / 7.0 + square * (1.0 / 9.0 + square / 11.0)))))
}

#[derive(Clone, Copy, Default)]
struct Sample {
    position: Point,
    time: u64,
}

#[derive(Default)]
pub(super) struct Velocity {
    samples: [Sample; 16],
    len: usize,
}

impl Velocity {
    pub fn record(&mut self, position: Point, time: u64) {
        if self.len > 0 && time <= self.samples[self.len - 1].time {
            self.samples[self.len - 1].position = position;
            return;
        }
        if self.len == self.samples.len() {
            self.samples.copy_within(1.., 0);
            self.len -= 1;
        }
        self.samples[self.len] = Sample { position, time };
        self.len += 1;
    }

    pub fn release(&self, axis: Axis, now: u64) -> f32 {
        let Some(last) = self.samples[..self.len].last() else {
            return 0.0;
        };
        if now.saturating_sub(last.time) >= 40 {
            return 0.0;
        }
        let mut count = 0.0;
        let (mut sum_t, mut sum_p, mut sum_tt, mut sum_tp) = (0.0, 0.0, 0.0, 0.0);
        for sample in self.samples[..self.len].iter().rev() {
            let age = last.time.saturating_sub(sample.time);
            if age > 100 {
                break;
            }
            let t = -(age as f32) / 1_000.0;
            // An upward finger movement increases the logical content offset.
            let p = axis_value(axis, last.position.delta(sample.position));
            let weight = 1.0 + (100 - age) as f32 / 100.0;
            count += weight;
            sum_t += weight * t;
            sum_p += weight * p;
            sum_tt += weight * t * t;
            sum_tp += weight * t * p;
        }
        let divisor = count * sum_tt - sum_t * sum_t;
        if divisor > 0.0 {
            (count * sum_tp - sum_t * sum_p) / divisor
        } else {
            0.0
        }
    }
}

pub(super) fn axis_value(axis: Axis, point: Point) -> f32 {
    match axis {
        Axis::Horizontal => point.x,
        Axis::Vertical => point.y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RANGE: Bounds = Bounds {
        max: 2_000.0,
        extent: 200.0,
    };

    #[test]
    fn wheel_snap_waits_for_idle_and_skips_the_inner_content() {
        let mut position = Position::default();
        let profile = ScrollPhysics::Direct;
        position.set_snap(100.0, false);
        position.shift(34.0, RANGE, 0);
        position.shift(30.0, RANGE, 90);
        assert!(!position.tick(profile, RANGE, 200));
        assert_eq!(position.offset, 64.0);
        assert!(position.tick(profile, RANGE, 280));
        assert!((64.0..100.0).contains(&position.offset));
        position.tick(profile, RANGE, 500);
        assert_eq!(position.offset, 100.0);
        position.shift(47.0, RANGE, 510);
        position.tick(profile, RANGE, 850);
        assert_eq!(position.offset, 147.0);
        position.shift(-108.0, RANGE, 900);
        position.tick(profile, RANGE, 1_300);
        assert_eq!(position.offset, 0.0);
    }

    #[test]
    fn a_flick_opens_the_sheet_and_reduced_motion_settles_immediately() {
        for profile in [
            ScrollPhysics::Direct,
            ScrollPhysics::Ios,
            ScrollPhysics::Android,
        ] {
            let mut position = Position::default();
            position.set_snap(100.0, true);
            position.drag(18.0, RANGE, profile, 30);
            position.release(300.0, profile, 33);
            assert_eq!(position.offset, 100.0);
            assert!(!position.animating());
        }
    }

    #[test]
    fn ios_projects_velocity_and_android_uses_overscroller_distance() {
        let ios = Coast::new(0.0, 1_000.0, ScrollPhysics::Ios, 0).unwrap();
        let android = Coast::new(0.0, 1_000.0, ScrollPhysics::Android, 0).unwrap();
        assert!((ios.distance() - 499.0).abs() < 0.02);
        assert!((android.distance() - 194.314).abs() < 0.02);
        assert!((android.duration - 555.18).abs() < 0.02);
        for coast in [ios, android] {
            let (distance, speed, done) = coast.sample(100.0);
            assert!(distance > 70.0 && speed > 0.0 && !done);
            assert!(coast.sample(200.0).0 > distance);
        }
    }

    #[test]
    fn edge_effects_rebound_and_reversed_drag_consumes_stretch_first() {
        for profile in [ScrollPhysics::Ios, ScrollPhysics::Android] {
            let mut position = Position::default();
            position.drag(-80.0, RANGE, profile, 5);
            assert_eq!(position.offset, 0.0);
            if profile == ScrollPhysics::Ios {
                assert!(position.translation(profile, RANGE.extent) < -30.0);
                assert_eq!(position.stretch(profile, RANGE.extent), 0.0);
            } else {
                assert_eq!(position.translation(profile, RANGE.extent), 0.0);
                assert!(position.stretch(profile, RANGE.extent) < -0.015);
            }
            position.release(0.0, profile, 5);
            position.tick(profile, RANGE, 30);
            assert!(position.catch(30));
            assert!(position.edge < 0.0);
            let correction = -position.edge;
            position.drag(correction + 8.0, RANGE, profile, 39);
            assert!((position.offset - 8.0).abs() < 0.001);
            assert_eq!(position.edge, 0.0);
        }
    }

    #[test]
    fn a_fling_hits_the_boundary_and_rebounds_at_either_refresh_rate() {
        for profile in [ScrollPhysics::Ios, ScrollPhysics::Android] {
            let mut fast = Position {
                offset: 50.0,
                ..Position::default()
            };
            let mut slow = Position {
                offset: 50.0,
                ..Position::default()
            };
            fast.release(-1_000.0, profile, 0);
            slow.release(-1_000.0, profile, 0);
            for now in (8..=96).step_by(8) {
                fast.tick(profile, RANGE, now);
            }
            for now in (16..=96).step_by(16) {
                slow.tick(profile, RANGE, now);
            }
            assert_eq!(fast.offset, 0.0);
            assert!(fast.edge < 0.0);
            assert!((fast.edge - slow.edge).abs() < 0.1);
            fast.tick(profile, RANGE, 1_000);
            assert_eq!(
                (fast.offset, fast.edge, fast.animating()),
                (0.0, 0.0, false)
            );
        }
    }

    #[test]
    fn velocity_tracks_a_flick_but_drops_a_held_release() {
        let mut velocity = Velocity::default();
        for (time, y) in [(0, 150.0), (10, 140.0), (27, 123.0), (40, 110.0)] {
            velocity.record(Point::new(0.0, y), time);
        }
        assert!((velocity.release(Axis::Vertical, 46) - 1_000.0).abs() < 0.01);
        assert_eq!(velocity.release(Axis::Vertical, 80), 0.0);
    }
}
