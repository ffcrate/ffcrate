use crate::{Action, ActionKind, Axis, Node, Point, Rect};

use super::{Easing, Keyframe, Motion, Pose, Timing, blend, math, unit};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReduceMotion {
    #[default]
    System,
    Always,
    Never,
}

/// A damped spring sampled by both renderers. A timeout settles at the target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub(crate) frequency: f32,
    pub(crate) damping: f32,
    pub(crate) milliseconds: u32,
    pub(crate) velocity: f32,
    pub(crate) clamp: bool,
}

impl Spring {
    pub fn physics(mass: f32, stiffness: f32, damping: f32) -> Self {
        let frequency =
            math::sqrt(positive(stiffness, 180.0) / positive(mass, 1.0)).clamp(0.1, 1_000.0);
        let ratio = positive(damping, 16.0) / (2.0 * positive(mass, 1.0) * frequency);
        let damping = ratio.clamp(0.03, 6.0);
        let slow_rate = if damping > 1.0 {
            frequency / (damping + math::sqrt(damping * damping - 1.0))
        } else {
            frequency * damping
        };
        let milliseconds = (7_000.0 / slow_rate).clamp(80.0, 10_000.0) as u32;
        Self {
            frequency,
            damping,
            milliseconds,
            velocity: 0.0,
            clamp: false,
        }
    }

    pub fn duration(milliseconds: u32, damping_ratio: f32) -> Self {
        let damping = positive(damping_ratio, 0.75).clamp(0.03, 6.0);
        let factor = if damping > 1.0 {
            damping + math::sqrt(damping * damping - 1.0)
        } else {
            1.0 / damping
        };
        Self {
            frequency: 7_000.0 * factor / milliseconds.max(1) as f32,
            damping,
            milliseconds,
            velocity: 0.0,
            clamp: false,
        }
    }

    pub fn velocity(mut self, per_second: f32) -> Self {
        self.velocity = super::finite(per_second).clamp(-100.0, 100.0);
        self
    }

    pub const fn overshoot_clamping(mut self, enabled: bool) -> Self {
        self.clamp = enabled;
        self
    }

    fn sample(self, time: f32) -> f32 {
        let w = self.frequency;
        let z = self.damping;
        let initial = self.velocity;
        let remaining = if z < 0.999 {
            let oscillation = w * math::sqrt(1.0 - z * z);
            let angle = oscillation * time;
            let coefficient = (z * w - initial) / oscillation;
            if self.clamp {
                // Once the first crossing occurs, keep the spring at the target.
                let crossing = first_crossing(coefficient);
                if angle >= crossing {
                    return 1.0;
                }
            }
            math::exp(-z * w * time) * (math::cos(angle) + coefficient * math::sin(angle))
        } else if z <= 1.001 {
            math::exp(-w * time) * (1.0 + (w - initial) * time)
        } else {
            let sum = z + math::sqrt(z * z - 1.0);
            let slow = -w / sum;
            let fast = -w * sum;
            let weight = (-initial - fast) / (slow - fast);
            weight * math::exp(slow * time) + (1.0 - weight) * math::exp(fast * time)
        };
        let progress = 1.0 - remaining;
        if self.clamp {
            progress.clamp(0.0, 1.0)
        } else {
            progress
        }
    }
}

fn first_crossing(coefficient: f32) -> f32 {
    let (mut lo, mut hi) = (0.0, core::f32::consts::PI);
    for _ in 0..12 {
        let mid = (lo + hi) * 0.5;
        if math::cos(mid) + coefficient * math::sin(mid) > 0.0 {
            lo = mid
        } else {
            hi = mid
        }
    }
    hi
}

fn positive(value: f32, fallback: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        fallback
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimationOptions {
    pub(crate) milliseconds: u32,
    pub(crate) delay_ms: u32,
    pub(crate) jitter_ms: u32,
    pub(crate) easing: Easing,
    pub(crate) spring: Option<Spring>,
    pub(crate) reduce: ReduceMotion,
    pub(crate) finish: u64,
}

impl AnimationOptions {
    pub const fn new(milliseconds: u32) -> Self {
        Self {
            milliseconds,
            delay_ms: 0,
            jitter_ms: 0,
            easing: Easing::EaseInOut,
            spring: None,
            reduce: ReduceMotion::System,
            finish: 0,
        }
    }

    pub const fn duration(mut self, milliseconds: u32) -> Self {
        self.milliseconds = milliseconds;
        if let Some(ref mut spring) = self.spring {
            spring.milliseconds = milliseconds;
        }
        self
    }

    pub const fn delay(mut self, milliseconds: u32) -> Self {
        self.delay_ms = milliseconds;
        self
    }

    /// Add a stable, per-key delay in the inclusive range from zero to this value.
    pub const fn random_delay(mut self, milliseconds: u32) -> Self {
        self.jitter_ms = milliseconds;
        self
    }

    pub const fn easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self.spring = None;
        self
    }

    pub const fn spring(mut self, spring: Spring) -> Self {
        self.spring = Some(spring);
        self
    }

    pub const fn reduce_motion(mut self, policy: ReduceMotion) -> Self {
        self.reduce = policy;
        self
    }

    /// Send one `ActionKind::AnimationEnd` to the scene on completion or interruption.
    pub const fn on_finish(mut self, action: u64) -> Self {
        self.finish = action;
        self
    }

    pub(crate) fn duration_ms(self) -> u32 {
        self.spring
            .map_or(self.milliseconds, |spring| spring.milliseconds)
    }

    pub(crate) fn delay_for(self, seed: u64) -> u32 {
        let hash = super::fingerprint([seed]);
        self.delay_ms
            .saturating_add((hash % (u64::from(self.jitter_ms) + 1)) as u32)
    }

    pub(crate) fn immediate(self, reduced: bool) -> bool {
        self.duration_ms() == 0
            || match self.reduce {
                ReduceMotion::System => reduced,
                ReduceMotion::Always => true,
                ReduceMotion::Never => false,
            }
    }

    pub(crate) fn phase(self, elapsed: u64, seed: u64, reduced: bool) -> (f32, bool) {
        if self.immediate(reduced) {
            return (1.0, false);
        }
        let duration = u64::from(self.duration_ms());
        let elapsed = elapsed.saturating_sub(u64::from(self.delay_for(seed)));
        if elapsed >= duration {
            (1.0, false)
        } else {
            (elapsed as f32 / duration as f32, true)
        }
    }

    pub(crate) fn ease(self, phase: f32) -> f32 {
        if phase <= 0.0 || phase >= 1.0 {
            return phase;
        }
        self.spring.map_or_else(
            || self.easing.sample(phase),
            |spring| spring.sample(phase * spring.milliseconds as f32 / 1_000.0),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationPhase {
    Entering,
    Exiting,
    Layout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationOutcome {
    Finished,
    Cancelled,
}

#[derive(Clone, Copy)]
pub(crate) struct AnimationEnd {
    pub(crate) target: u64,
    pub(crate) action: u64,
    pub(crate) phase: AnimationPhase,
}

impl AnimationEnd {
    pub(crate) fn action(self, finished: bool) -> Option<Action> {
        if self.action == 0 {
            return None;
        }
        let mut action = Action::new(self.target, self.action, ActionKind::AnimationEnd);
        action.value = match (self.phase, finished) {
            (AnimationPhase::Entering, true) => "enter:finished",
            (AnimationPhase::Entering, false) => "enter:cancelled",
            (AnimationPhase::Exiting, true) => "exit:finished",
            (AnimationPhase::Exiting, false) => "exit:cancelled",
            (AnimationPhase::Layout, true) => "layout:finished",
            (AnimationPhase::Layout, false) => "layout:cancelled",
        }
        .into();
        Some(action)
    }
}

impl Action {
    pub fn animation_outcome(&self) -> Option<(AnimationPhase, AnimationOutcome)> {
        if self.kind != ActionKind::AnimationEnd {
            return None;
        }
        let (phase, outcome) = self.value.split_once(':')?;
        let phase = match phase {
            "enter" => AnimationPhase::Entering,
            "exit" => AnimationPhase::Exiting,
            "layout" => AnimationPhase::Layout,
            _ => return None,
        };
        let outcome = match outcome {
            "finished" => AnimationOutcome::Finished,
            "cancelled" => AnimationOutcome::Cancelled,
            _ => return None,
        };
        Some((phase, outcome))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionDirection {
    Left,
    Right,
    Up,
    Down,
}

impl MotionDirection {
    fn offset(self, distance: f32) -> Point {
        match self {
            Self::Left => Point::new(-distance, 0.0),
            Self::Right => Point::new(distance, 0.0),
            Self::Up => Point::new(0.0, -distance),
            Self::Down => Point::new(0.0, distance),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlipStyle {
    Easy(Axis),
    Toward(MotionDirection),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RotationCorner {
    DownLeft,
    DownRight,
    UpLeft,
    UpRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoomStyle {
    Center,
    From(MotionDirection),
    EasyUp,
    EasyDown,
    Rotate,
}

/// The preset describes the pose outside the tree. Entering and Exiting choose
/// which direction to play it and accept different settings for the same preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresencePreset {
    Fade(Option<MotionDirection>),
    Bounce(Option<MotionDirection>),
    Flip(FlipStyle),
    LightSpeed(MotionDirection),
    Pinwheel,
    Roll(MotionDirection),
    Rotate(RotationCorner),
    Slide(MotionDirection),
    Stretch(Axis),
    Zoom(ZoomStyle),
}

impl PresencePreset {
    fn motion(self, entering: bool) -> PhaseClip {
        use MotionDirection::{Down, Left, Right, Up};
        let identity = Pose::IDENTITY;
        let hidden = identity.opacity(0.0);
        let relative = |pose: Pose, direction: MotionDirection, factor| {
            let offset = direction.offset(factor);
            pose.translate_relative(offset.x, offset.y)
        };
        let rotate_from = |direction: MotionDirection| {
            if matches!(direction, Left | Down) {
                -1.0
            } else {
                1.0
            }
        };
        let mut middle = [None; 2];
        let (outside, duration) = match self {
            Self::Fade(direction) => (
                direction.map_or(hidden, |direction| {
                    let offset = direction.offset(25.0);
                    hidden.translate(offset.x, offset.y)
                }),
                300,
            ),
            Self::Bounce(direction) => {
                middle = [
                    Some((
                        0.58,
                        direction
                            .map_or(identity.scale(1.10, 1.10), |d| relative(identity, d, -0.10)),
                    )),
                    Some((
                        0.78,
                        direction
                            .map_or(identity.scale(0.94, 0.94), |d| relative(identity, d, 0.06)),
                    )),
                ];
                (
                    direction.map_or(hidden.scale(0.2, 0.2), |d| relative(identity, d, 1.2)),
                    600,
                )
            }
            Self::Flip(style) => {
                let pose = match style {
                    FlipStyle::Easy(Axis::Horizontal) => hidden.tilt(90.0, 0.0),
                    FlipStyle::Easy(Axis::Vertical) => hidden.tilt(0.0, 90.0),
                    FlipStyle::Toward(d @ (Up | Down)) => {
                        relative(hidden.tilt(rotate_from(d) * 90.0, 0.0), d, 0.42)
                    }
                    FlipStyle::Toward(d @ (Left | Right)) => {
                        relative(hidden.tilt(0.0, rotate_from(d) * 90.0), d, 0.42)
                    }
                };
                (pose, 420)
            }
            Self::LightSpeed(d) => {
                let shear = rotate_from(d) * 0.63;
                middle = [
                    Some((0.65, identity.skew(-shear * 0.6, 0.0))),
                    Some((0.84, identity.skew(shear * 0.2, 0.0))),
                ];
                (relative(hidden.skew(shear, 0.0), d, 1.2), 380)
            }
            Self::Pinwheel => (hidden.scale(0.0, 0.0).rotate(-300.0), 420),
            Self::Roll(d) => (relative(hidden.rotate(rotate_from(d) * 132.0), d, 1.1), 400),
            Self::Rotate(corner) => {
                let (x, y, degrees) = match corner {
                    RotationCorner::DownLeft => (0.0, 1.0, -72.0),
                    RotationCorner::DownRight => (1.0, 1.0, 72.0),
                    RotationCorner::UpLeft => (0.0, 0.0, 72.0),
                    RotationCorner::UpRight => (1.0, 0.0, -72.0),
                };
                (hidden.origin(x, y).rotate(degrees), 380)
            }
            Self::Slide(d) => (relative(identity, d, 1.0), 340),
            Self::Stretch(Axis::Horizontal) => (identity.scale(0.0, 1.0), 340),
            Self::Stretch(Axis::Vertical) => (identity.scale(1.0, 0.0), 340),
            Self::Zoom(style) => {
                let zoom = hidden.scale(0.12, 0.12);
                let pose = match style {
                    ZoomStyle::Center => zoom,
                    ZoomStyle::From(d) => relative(zoom, d, 1.0),
                    ZoomStyle::EasyUp => relative(zoom, Up, 0.4),
                    ZoomStyle::EasyDown => relative(zoom, Down, 0.4),
                    ZoomStyle::Rotate => zoom.rotate(-180.0),
                };
                (pose, 380)
            }
        };
        let identity = identity.origin(outside.origin.x, outside.origin.y);
        let frames = [
            Some((0.0, outside)),
            middle[0],
            middle[1],
            Some((1.0, identity)),
        ]
        .into_iter()
        .flatten()
        .map(|(at, pose)| Keyframe::new(if entering { at } else { 1.0 - at }).pose(pose));
        PhaseClip::new(AnimationOptions::new(duration), frames)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PhaseClip {
    pub(crate) options: AnimationOptions,
    pub(crate) motion: Motion,
}

impl PhaseClip {
    fn new(options: AnimationOptions, frames: impl IntoIterator<Item = Keyframe>) -> Self {
        Self {
            options,
            motion: Motion::new(Timing::new(options.milliseconds), frames),
        }
    }

    pub(crate) fn sample(&self, phase: f32, interrupted: Option<Pose>) -> Pose {
        let pose = if self.options.spring.is_some() {
            self.motion
                .sample_with_easing(self.options.ease(phase), Easing::Linear)
                .pose
        } else {
            self.motion
                .sample_with_easing(phase, self.options.easing)
                .pose
        };
        let Some(start) = interrupted else {
            return pose;
        };
        if phase <= 0.0 {
            return start;
        }
        // Keep the exact interruption pose and ease the correction out over the next clip.
        let first = self.motion.frames[0].pose;
        let amount = self.options.easing.sample(phase).clamp(0.0, 1.0);
        let adjust = |value, from, previous| value + (previous - from) * (1.0 - amount);
        let adjust_point = |value: Point, from: Point, old: Point| {
            Point::new(
                adjust(value.x, from.x, old.x),
                adjust(value.y, from.y, old.y),
            )
        };
        Pose {
            opacity: adjust(pose.opacity, first.opacity, start.opacity).clamp(0.0, 1.0),
            translation: adjust_point(pose.translation, first.translation, start.translation),
            relative: adjust_point(pose.relative, first.relative, start.relative),
            scale: adjust_point(pose.scale, first.scale, start.scale),
            turn: adjust(pose.turn, first.turn, start.turn),
            tilt: adjust_point(pose.tilt, first.tilt, start.tilt),
            skew: adjust_point(pose.skew, first.skew, start.skew),
            origin: adjust_point(pose.origin, first.origin, start.origin),
        }
    }
}

macro_rules! phase {
    ($name:ident, $entering:expr) => {
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name(pub(crate) PhaseClip);

        impl $name {
            pub fn preset(preset: PresencePreset) -> Self {
                Self(preset.motion($entering))
            }

            pub fn keyframes(
                options: AnimationOptions,
                frames: impl IntoIterator<Item = Keyframe>,
            ) -> Self {
                Self(PhaseClip::new(options, frames))
            }

            pub fn options(mut self, options: AnimationOptions) -> Self {
                self.0.options = options;
                self
            }

            pub fn from(mut self, pose: Pose) -> Self {
                self.0.motion.frames[0].pose = pose;
                self
            }

            pub fn to(mut self, pose: Pose) -> Self {
                self.0.motion.frames.last_mut().unwrap().pose = pose;
                self
            }

            pub fn duration(mut self, ms: u32) -> Self {
                self.0.options = self.0.options.duration(ms);
                self
            }
            pub fn delay(mut self, ms: u32) -> Self {
                self.0.options = self.0.options.delay(ms);
                self
            }
            pub fn random_delay(mut self, ms: u32) -> Self {
                self.0.options = self.0.options.random_delay(ms);
                self
            }
            pub fn easing(mut self, easing: Easing) -> Self {
                self.0.options = self.0.options.easing(easing);
                self
            }
            pub fn spring(mut self, spring: Spring) -> Self {
                self.0.options = self.0.options.spring(spring);
                self
            }
            pub fn reduce_motion(mut self, policy: ReduceMotion) -> Self {
                self.0.options = self.0.options.reduce_motion(policy);
                self
            }
            pub fn on_finish(mut self, action: u64) -> Self {
                self.0.options = self.0.options.on_finish(action);
                self
            }
        }
    };
}
phase!(Entering, true);
phase!(Exiting, false);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PresenceMode {
    /// Exit visuals do not participate in layout. New children enter immediately.
    #[default]
    Sync,
    /// New entering children wait until the group's exits finish.
    Wait,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PresenceSpec {
    pub(crate) mode: PresenceMode,
    pub(crate) initial: bool,
}

/// Group the lifecycle of keyed descendants. Children opt into entering and exiting.
pub struct Presence(Node);

impl Presence {
    pub fn new(key: u64) -> Self {
        let mut node = Node::view().key(key);
        node.presence = Some(PresenceSpec {
            mode: PresenceMode::Sync,
            initial: true,
        });
        Self(node)
    }

    pub fn with_children(key: u64, children: impl IntoIterator<Item = Node>) -> Self {
        let mut presence = Self::new(key);
        presence.0 = presence.0.children(children);
        presence
    }

    pub fn mode(mut self, mode: PresenceMode) -> Self {
        self.0.presence.as_mut().unwrap().mode = mode;
        self
    }

    /// Choose whether descendants enter when the boundary itself first mounts.
    pub fn initial(mut self, initial: bool) -> Self {
        self.0.presence.as_mut().unwrap().initial = initial;
        self
    }

    pub fn child(mut self, child: impl Into<Node>) -> Self {
        self.0 = self.0.child(child);
        self
    }
}

impl From<Presence> for Node {
    fn from(presence: Presence) -> Self {
        presence.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LayoutPreset {
    #[default]
    Linear,
    Sequenced {
        reverse: bool,
    },
    Fading,
    Jumping {
        height: f32,
    },
    Curved {
        x: Easing,
        y: Easing,
        width: Easing,
        height: Easing,
    },
    EntryExit,
}

/// Animate a retained keyed node between its old and new layout rectangles.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutTransition {
    pub(crate) preset: LayoutPreset,
    pub(crate) options: AnimationOptions,
    pub(crate) entering: Option<Entering>,
    pub(crate) exiting: Option<Exiting>,
    pub(crate) viewport_relative: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct LayoutFrame {
    pub(crate) axes: [f32; 4],
    pub(crate) lift: f32,
    pub(crate) pose: Pose,
}

impl LayoutFrame {
    pub(crate) fn bounds(self, from: Rect, to: Rect) -> Rect {
        let [x, y, w, h] = self.axes;
        Rect::new(
            blend(from.x, to.x, x),
            blend(from.y, to.y, y) + self.lift,
            blend(from.width, to.width, w).max(0.0),
            blend(from.height, to.height, h).max(0.0),
        )
    }
}

impl LayoutTransition {
    pub const fn new(preset: LayoutPreset) -> Self {
        Self {
            preset,
            options: AnimationOptions::new(320),
            entering: None,
            exiting: None,
            viewport_relative: false,
        }
    }

    pub(crate) const fn viewport_relative(mut self) -> Self {
        self.viewport_relative = true;
        self
    }

    pub fn entry_exit(exiting: Exiting, entering: Entering) -> Self {
        let duration = exiting
            .0
            .options
            .duration_ms()
            .saturating_add(entering.0.options.duration_ms());
        Self::new(LayoutPreset::EntryExit)
            .duration(duration)
            .entering(entering)
            .exiting(exiting)
    }

    pub fn entering(mut self, entering: Entering) -> Self {
        self.entering = Some(entering);
        self
    }
    pub fn exiting(mut self, exiting: Exiting) -> Self {
        self.exiting = Some(exiting);
        self
    }
    pub const fn options(mut self, options: AnimationOptions) -> Self {
        self.options = options;
        self
    }
    pub const fn duration(mut self, ms: u32) -> Self {
        self.options = self.options.duration(ms);
        self
    }
    pub const fn delay(mut self, ms: u32) -> Self {
        self.options = self.options.delay(ms);
        self
    }
    pub const fn random_delay(mut self, ms: u32) -> Self {
        self.options = self.options.random_delay(ms);
        self
    }
    pub const fn easing(mut self, easing: Easing) -> Self {
        self.options = self.options.easing(easing);
        self
    }
    pub const fn spring(mut self, spring: Spring) -> Self {
        self.options = self.options.spring(spring);
        self
    }
    pub const fn reduce_motion(mut self, policy: ReduceMotion) -> Self {
        self.options = self.options.reduce_motion(policy);
        self
    }
    pub const fn on_finish(mut self, action: u64) -> Self {
        self.options = self.options.on_finish(action);
        self
    }

    pub(crate) fn switch_at(&self) -> Option<f32> {
        match self.preset {
            LayoutPreset::Fading => Some(0.5),
            LayoutPreset::EntryExit => {
                let out = self
                    .exiting
                    .as_ref()
                    .map_or(300, |value| value.0.options.duration_ms())
                    as f32;
                let enter = self
                    .entering
                    .as_ref()
                    .map_or(300, |value| value.0.options.duration_ms())
                    as f32;
                Some((out / (out + enter).max(1.0)).clamp(0.001, 0.999))
            }
            _ => None,
        }
    }

    pub(crate) fn sample(&self, phase: f32) -> LayoutFrame {
        let eased = self.options.ease(phase);
        let mut frame = LayoutFrame {
            axes: [eased; 4],
            lift: 0.0,
            pose: Pose::IDENTITY,
        };
        match self.preset {
            LayoutPreset::Linear => {}
            LayoutPreset::Sequenced { reverse } => {
                let early = self.options.ease(unit(phase * 2.0, 0.0));
                let late = self.options.ease(unit(phase * 2.0 - 1.0, 0.0));
                let (x, y) = if reverse {
                    (late, early)
                } else {
                    (early, late)
                };
                frame.axes = [x, y, x, y];
            }
            LayoutPreset::Fading | LayoutPreset::EntryExit => {
                let switch = self.switch_at().unwrap();
                if phase < switch {
                    let part = phase / switch;
                    frame.axes = [0.0; 4];
                    frame.pose = self
                        .exiting
                        .as_ref()
                        .filter(|_| self.preset == LayoutPreset::EntryExit)
                        .map_or_else(
                            || Pose::IDENTITY.opacity(1.0 - self.options.ease(part)),
                            |clip| clip.0.sample(part, None),
                        );
                } else {
                    let part = (phase - switch) / (1.0 - switch);
                    frame.axes = [1.0; 4];
                    frame.pose = self
                        .entering
                        .as_ref()
                        .filter(|_| self.preset == LayoutPreset::EntryExit)
                        .map_or_else(
                            || Pose::IDENTITY.opacity(self.options.ease(part)),
                            |clip| clip.0.sample(part, None),
                        );
                }
            }
            LayoutPreset::Jumping { height } => {
                frame.lift = -super::finite(height).abs() * 4.0 * phase * (1.0 - phase);
            }
            LayoutPreset::Curved {
                x,
                y,
                width,
                height,
            } => {
                let time = if self.options.spring.is_some() {
                    eased.clamp(0.0, 1.0)
                } else {
                    phase
                };
                frame.axes = [x, y, width, height].map(|axis| axis.sample(time));
            }
        }
        if phase >= 1.0 {
            frame.pose = Pose::IDENTITY;
        }
        frame
    }
}
