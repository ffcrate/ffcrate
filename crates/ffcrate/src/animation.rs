use alloc::{collections::BTreeMap, vec::Vec};

use crate::{Color, Point, style::Style};

mod disclosure;
mod hero;
pub(crate) mod layout_input;
mod lifecycle;
mod math;
mod widgets;
pub(crate) use disclosure::Disclosures;
pub use hero::Hero;
pub(crate) use hero::HeroSpec;
pub(crate) use lifecycle::{AnimationEnd, PhaseClip, PresenceSpec};
pub use lifecycle::{
    AnimationOptions, AnimationOutcome, AnimationPhase, Entering, Exiting, FlipStyle, LayoutPreset,
    LayoutTransition, MotionDirection, Presence, PresenceMode, PresencePreset, ReduceMotion,
    RotationCorner, Spring, ZoomStyle,
};
pub use widgets::{AnimatedNumber, NumberFormat, ProgressRing};
pub(crate) use widgets::{NumberSpec, RingSpec};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Animate {
    Width,
    Height,
    Opacity,
    TranslateX,
    TranslateY,
    Background,
    Foreground,
    Progress,
    Collapse,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Easing {
    Linear,
    #[default]
    EaseOut,
    EaseInOut,
    EaseIn,
    QuadraticIn,
    QuadraticOut,
    QuadraticInOut,
    SineInOut,
    BackOut,
}

pub(crate) const SELECTION_DURATION: u32 = 220;
pub(crate) const SELECTION_EASING: Easing = Easing::EaseOut;

impl Easing {
    /// Evaluate the curve at a fraction of the animation's duration.
    pub fn sample(self, t: f32) -> f32 {
        let back = 1.0 - t;
        match self {
            Self::Linear => t,
            Self::EaseOut => 1.0 - back * back * back,
            Self::EaseInOut => t * t * (3.0 - 2.0 * t),
            Self::EaseIn => t * t * t,
            Self::QuadraticIn => t * t,
            Self::QuadraticOut => 1.0 - back * back,
            Self::QuadraticInOut if t < 0.5 => 2.0 * t * t,
            Self::QuadraticInOut => 1.0 - 2.0 * back * back,
            Self::SineInOut => (1.0 - math::cos(core::f32::consts::PI * t)) * 0.5,
            Self::BackOut => 1.0 + (t - 1.0) * (t - 1.0) * (2.70158 * (t - 1.0) + 1.70158),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Once,
    Times(u16),
    Forever,
}

/// Shared playback timing for component keyframes and vector strokes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    pub(crate) milliseconds: u32,
    pub(crate) delay_ms: u32,
    pub(crate) easing: Easing,
    pub(crate) repeat: Repeat,
    pub(crate) alternate: bool,
}

impl Timing {
    pub const fn new(milliseconds: u32) -> Self {
        Self {
            milliseconds,
            delay_ms: 0,
            easing: Easing::EaseOut,
            repeat: Repeat::Once,
            alternate: false,
        }
    }

    pub const fn delay(mut self, milliseconds: u32) -> Self {
        self.delay_ms = milliseconds;
        self
    }

    pub const fn easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }

    pub const fn repeat(mut self, repeat: Repeat) -> Self {
        self.repeat = repeat;
        self
    }

    pub const fn alternate(mut self, alternate: bool) -> Self {
        self.alternate = alternate;
        self
    }

    pub(crate) const fn iterations(self) -> Option<u64> {
        match self.repeat {
            Repeat::Once | Repeat::Times(0) => Some(1),
            Repeat::Times(count) => Some(count as u64),
            Repeat::Forever => None,
        }
    }

    pub(crate) fn end(self) -> f32 {
        if self.alternate
            && self
                .iterations()
                .is_some_and(|count| count.is_multiple_of(2))
        {
            0.0
        } else {
            1.0
        }
    }

    fn phase(self, elapsed: u64) -> (f32, bool) {
        let duration = u64::from(self.milliseconds);
        if duration == 0 {
            return (self.end(), false);
        }
        let elapsed = elapsed.saturating_sub(u64::from(self.delay_ms));
        let cycle = elapsed / duration;
        if self
            .iterations()
            .is_some_and(|iterations| cycle >= iterations)
        {
            return (self.end(), false);
        }
        let position = (elapsed % duration) as f32 / duration as f32;
        let reverse = self.alternate && !cycle.is_multiple_of(2);
        (if reverse { 1.0 - position } else { position }, true)
    }

    pub(crate) fn signature(self) -> u64 {
        fingerprint([
            u64::from(self.milliseconds),
            u64::from(self.delay_ms),
            self.easing as u64,
            self.iterations().unwrap_or(u64::MAX),
            u64::from(self.alternate),
        ])
    }
}

/// A visual pose relative to the node's declared styles and layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub(crate) opacity: f32,
    pub(crate) translation: Point,
    pub(crate) relative: Point,
    pub(crate) scale: Point,
    pub(crate) turn: f32,
    pub(crate) tilt: Point,
    pub(crate) skew: Point,
    pub(crate) origin: Point,
}

impl Default for Pose {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Pose {
    pub const IDENTITY: Self = Self {
        opacity: 1.0,
        translation: Point::new(0.0, 0.0),
        relative: Point::new(0.0, 0.0),
        scale: Point::new(1.0, 1.0),
        turn: 0.0,
        tilt: Point::new(0.0, 0.0),
        skew: Point::new(0.0, 0.0),
        origin: Point::new(0.5, 0.5),
    };

    pub fn opacity(mut self, value: f32) -> Self {
        self.opacity = unit(value, 1.0);
        self
    }

    pub fn translate(mut self, x: f32, y: f32) -> Self {
        self.translation = Point::new(finite(x), finite(y));
        self
    }

    /// Translate by fractions of the element's own width and height.
    pub fn translate_relative(mut self, x: f32, y: f32) -> Self {
        self.relative = Point::new(finite(x), finite(y));
        self
    }

    pub fn scale(mut self, x: f32, y: f32) -> Self {
        self.scale = Point::new(finite(x), finite(y));
        self
    }

    pub fn rotate(mut self, degrees: f32) -> Self {
        self.turn = finite(degrees);
        self
    }

    /// Project rotations about the X and Y axes onto the plane of the view.
    pub fn tilt(mut self, x_degrees: f32, y_degrees: f32) -> Self {
        self.tilt = Point::new(finite(x_degrees), finite(y_degrees));
        self
    }

    /// Specify shear factors on the X and Y axes.
    pub fn skew(mut self, x: f32, y: f32) -> Self {
        self.skew = Point::new(finite(x), finite(y));
        self
    }

    /// Set the transform origin as fractions of the element's dimensions.
    pub fn origin(mut self, x: f32, y: f32) -> Self {
        self.origin = Point::new(unit(x, 0.5), unit(y, 0.5));
        self
    }

    pub(crate) fn blend(self, target: Self, progress: f32) -> Self {
        let point =
            |a: Point, b: Point| Point::new(blend(a.x, b.x, progress), blend(a.y, b.y, progress));
        Self {
            opacity: blend(self.opacity, target.opacity, progress).clamp(0.0, 1.0),
            translation: point(self.translation, target.translation),
            relative: point(self.relative, target.relative),
            scale: point(self.scale, target.scale),
            turn: blend(self.turn, target.turn, progress),
            tilt: point(self.tilt, target.tilt),
            skew: point(self.skew, target.skew),
            origin: point(self.origin, target.origin),
        }
    }

    pub(crate) fn basis(self) -> [f32; 4] {
        let angle = (self.turn % 360.0).to_radians();
        let (sin, cos) = (math::sin(angle), math::cos(angle));
        let x = self.scale.x * math::cos((self.tilt.y % 360.0).to_radians());
        let y = self.scale.y * math::cos((self.tilt.x % 360.0).to_radians());
        [
            x * (cos - sin * self.skew.y),
            x * (sin + cos * self.skew.y),
            y * (cos * self.skew.x - sin),
            y * (sin * self.skew.x + cos),
        ]
    }

    pub(crate) fn values(self) -> [f32; 12] {
        [
            self.opacity,
            self.translation.x,
            self.translation.y,
            self.relative.x,
            self.relative.y,
            self.scale.x,
            self.scale.y,
            self.turn,
            self.tilt.x,
            self.tilt.y,
            self.skew.x,
            self.skew.y,
        ]
    }
}

/// A normalized point on a clip with an optional easing for the preceding segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keyframe {
    pub(crate) at: f32,
    pub(crate) pose: Pose,
    pub(crate) easing: Option<Easing>,
}

impl Keyframe {
    pub fn new(at: f32) -> Self {
        Self {
            at: unit(at, 0.0),
            pose: Pose::IDENTITY,
            easing: None,
        }
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.pose = self.pose.opacity(opacity);
        self
    }

    pub fn translate(mut self, x: f32, y: f32) -> Self {
        self.pose = self.pose.translate(x, y);
        self
    }

    pub fn pose(mut self, pose: Pose) -> Self {
        self.pose = pose;
        self
    }

    pub fn easing(mut self, easing: Easing) -> Self {
        self.easing = Some(easing);
        self
    }
}

fn unit(value: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        fallback
    }
}

fn finite(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionPreset {
    FadeIn,
    SlideUp,
    Pulse,
    Shake,
}

/// A keyed, replayable component clip. A target change is handled by `Transition`.
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    pub(crate) timing: Timing,
    pub(crate) frames: Vec<Keyframe>,
    pub(crate) revision: u64,
    pub(crate) presentation: Pose,
}

impl Motion {
    pub fn new(timing: Timing, frames: impl IntoIterator<Item = Keyframe>) -> Self {
        let mut frames: Vec<_> = frames.into_iter().collect();
        frames.sort_by(|left, right| left.at.total_cmp(&right.at));
        frames.dedup_by(|right, left| {
            if right.at == left.at {
                *left = *right;
                true
            } else {
                false
            }
        });
        if frames.is_empty() {
            frames.push(Keyframe::new(0.0));
        }
        let first = frames[0];
        if first.at > 0.0 {
            frames.insert(0, Keyframe { at: 0.0, ..first });
        }
        let last = *frames.last().unwrap();
        if last.at < 1.0 {
            frames.push(Keyframe { at: 1.0, ..last });
        }
        Self {
            timing,
            frames,
            revision: 0,
            presentation: Pose::IDENTITY,
        }
    }

    pub fn preset(preset: MotionPreset, timing: Timing) -> Self {
        let first = Keyframe::new(0.0);
        let last = Keyframe::new(1.0);
        match preset {
            MotionPreset::FadeIn => Self::new(timing, [first.opacity(0.0), last]),
            MotionPreset::SlideUp => {
                Self::new(timing, [first.opacity(0.0).translate(0.0, 14.0), last])
            }
            MotionPreset::Pulse => {
                Self::new(timing, [first, Keyframe::new(0.5).opacity(0.44), last])
            }
            MotionPreset::Shake => Self::new(
                timing,
                [
                    first,
                    Keyframe::new(0.25).translate(-5.0, 0.0),
                    Keyframe::new(0.5).translate(5.0, 0.0),
                    Keyframe::new(0.75).translate(-3.0, 0.0),
                    last,
                ],
            ),
        }
    }

    /// Restart when the revision changes. The node keeps its mounted identity.
    pub fn replay(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    pub(crate) fn sample(&self, at: f32) -> Keyframe {
        self.sample_with_easing(at, self.timing.easing)
    }

    pub(crate) fn sample_with_easing(&self, at: f32, easing: Easing) -> Keyframe {
        let next = self
            .frames
            .partition_point(|frame| frame.at < at)
            .clamp(1, self.frames.len() - 1);
        let (from, to) = (self.frames[next - 1], self.frames[next]);
        let progress = (at - from.at) / (to.at - from.at);
        let progress = if at < 0.0 || at > 1.0 {
            progress
        } else {
            to.easing.unwrap_or(easing).sample(progress.clamp(0.0, 1.0))
        };
        Keyframe::new(at).pose(from.pose.blend(to.pose, progress))
    }

    pub(crate) fn signature(&self) -> u64 {
        fingerprint([self.timing.signature(), self.revision].into_iter().chain(
            self.frames.iter().flat_map(|frame| {
                frame
                    .pose
                    .values()
                    .into_iter()
                    .chain([frame.at, frame.pose.origin.x, frame.pose.origin.y])
                    .map(|value| u64::from(value.to_bits()))
                    .chain([frame.easing.map_or(0, |ease| ease as u64 + 1)])
            }),
        ))
    }
}

pub(crate) fn fingerprint(values: impl IntoIterator<Item = u64>) -> u64 {
    values
        .into_iter()
        .fold(0xcbf2_9ce4_8422_2325, |hash, value| {
            (hash ^ value).wrapping_mul(0x100_0000_01b3)
        })
}

fn blend(from: f32, to: f32, progress: f32) -> f32 {
    from + (to - from) * progress
}

/// A transition to the latest value declared on a keyed node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transition {
    pub(crate) property: Animate,
    pub(crate) milliseconds: u32,
    pub(crate) easing: Easing,
}

impl Transition {
    pub const fn new(property: Animate, milliseconds: u32) -> Self {
        Self {
            property,
            milliseconds,
            easing: Easing::EaseOut,
        }
    }
    pub const fn easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Value {
    Scalar(f32),
    Color(Color),
}

impl Value {
    fn blend(self, target: Self, progress: f32) -> Self {
        match (self, target) {
            (Self::Scalar(from), Self::Scalar(to)) => Self::Scalar(from + (to - from) * progress),
            (Self::Color(from), Self::Color(to)) => Self::Color(from.mix(to, progress)),
            _ => target,
        }
    }
}

struct Tween {
    from: Value,
    target: Value,
    start: u64,
    transition: Transition,
    frame: u64,
}

impl Tween {
    fn retarget(&mut self, target: Value, transition: Transition, now: u64) {
        if self.target != target
            || (transition.milliseconds == 0 && self.transition.milliseconds != 0)
        {
            self.from = self.sample(now).0;
            self.target = target;
            self.start = now;
            self.transition = transition;
        }
    }

    fn sample(&self, now: u64) -> (Value, bool) {
        let elapsed = now.saturating_sub(self.start);
        let duration = u64::from(self.transition.milliseconds);
        if elapsed >= duration || self.from == self.target {
            return (self.target, false);
        }
        let progress = self
            .transition
            .easing
            .sample(elapsed as f32 / duration as f32);
        (self.from.blend(self.target, progress), true)
    }
}

struct Playback {
    signature: u64,
    start: u64,
    frame: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Channel {
    Component,
    Stroke,
}

#[derive(Default)]
pub(crate) struct Animations {
    motions: BTreeMap<(u64, Animate), Tween>,
    playback: BTreeMap<(u64, Channel), Playback>,
    frame: u64,
    pub(crate) active: bool,
    pub(crate) layout_active: bool,
    pub(crate) paint_active: bool,
    pub(crate) reduced: bool,
}

impl Animations {
    pub(crate) fn begin(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        self.active = false;
        self.layout_active = false;
        self.paint_active = false;
    }
    pub(crate) fn end(&mut self) {
        self.motions.retain(|_, motion| motion.frame == self.frame);
        self.playback.retain(|_, clip| clip.frame == self.frame);
    }

    pub(crate) fn phase(
        &mut self,
        key: u64,
        channel: Channel,
        signature: u64,
        timing: Timing,
        now: u64,
    ) -> f32 {
        if self.reduced {
            return timing.end();
        }
        let playback = self.playback.entry((key, channel)).or_insert(Playback {
            signature,
            start: now,
            frame: self.frame,
        });
        if playback.signature != signature {
            playback.signature = signature;
            playback.start = now;
        }
        playback.frame = self.frame;
        let (position, active) = timing.phase(now.saturating_sub(playback.start));
        self.active |= active;
        self.paint_active |= active;
        position
    }
    pub(crate) fn apply(&mut self, style: &mut Style, key: u64, now: u64) {
        if self.reduced {
            return;
        }
        for &transition in &style.transitions {
            let property = transition.property;
            let target = match property {
                Animate::Width => style.width.map(Value::Scalar),
                Animate::Height => style.height.map(Value::Scalar),
                Animate::Opacity => Some(Value::Scalar(style.opacity)),
                Animate::TranslateX => Some(Value::Scalar(style.translation.x)),
                Animate::TranslateY => Some(Value::Scalar(style.translation.y)),
                Animate::Background => Some(Value::Color(style.background)),
                Animate::Foreground => Some(Value::Color(style.foreground)),
                Animate::Progress => style.progress.map(Value::Scalar),
                Animate::Collapse => continue,
            };
            let Some(target) = target else {
                continue;
            };
            let motion = self.motions.entry((key, property)).or_insert(Tween {
                from: target,
                target,
                start: now,
                transition,
                frame: self.frame,
            });
            motion.frame = self.frame;
            motion.retarget(target, transition, now);
            let (value, active) = motion.sample(now);
            self.active |= active;
            if matches!(property, Animate::Width | Animate::Height) {
                self.layout_active |= active;
            } else {
                self.paint_active |= active;
            }
            match (property, value) {
                (Animate::Width, Value::Scalar(value)) => style.width = Some(value),
                (Animate::Height, Value::Scalar(value)) => style.height = Some(value),
                (Animate::Opacity, Value::Scalar(value)) => style.opacity = value,
                (Animate::TranslateX, Value::Scalar(value)) => style.translation.x = value,
                (Animate::TranslateY, Value::Scalar(value)) => style.translation.y = value,
                (Animate::Background, Value::Color(value)) => style.background = value,
                (Animate::Foreground, Value::Color(value)) => style.foreground = value,
                (Animate::Progress, Value::Scalar(value)) => style.progress = Some(value),
                _ => {}
            }
        }
    }

    pub(crate) fn resample_layout(&mut self, style: &mut Style, key: u64, now: u64) {
        for (property, dimension) in [
            (Animate::Width, &mut style.width),
            (Animate::Height, &mut style.height),
        ] {
            if let Some(tween) = self.motions.get(&(key, property)) {
                let (value, active) = tween.sample(now);
                if let Value::Scalar(value) = value {
                    *dimension = Some(value);
                }
                self.layout_active |= active;
            }
        }
    }
}
