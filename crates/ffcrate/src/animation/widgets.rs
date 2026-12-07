use alloc::{format, string::String, vec::Vec};
use core::f32::consts::TAU;

use super::{AnimationOptions, math};
use crate::{Canvas, Color, ColorRole, Node, Point, Rect, Theme};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NumberFormat {
    pub(crate) decimals: u8,
    pub(crate) group: Option<char>,
    pub(crate) decimal: char,
    pub(crate) prefix: String,
    pub(crate) suffix: String,
}

impl Default for NumberFormat {
    fn default() -> Self {
        Self::new(0)
    }
}

impl NumberFormat {
    pub fn new(decimals: u8) -> Self {
        Self {
            decimals: decimals.min(9),
            group: None,
            decimal: '.',
            prefix: String::new(),
            suffix: String::new(),
        }
    }

    pub fn group(mut self, separator: char) -> Self {
        self.group = Some(separator);
        self
    }
    pub fn decimal(mut self, separator: char) -> Self {
        self.decimal = separator;
        self
    }
    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }
    pub fn suffix(mut self, suffix: impl Into<String>) -> Self {
        self.suffix = suffix.into();
        self
    }

    pub fn format(&self, value: f64) -> String {
        let precision = usize::from(self.decimals);
        let value = finite(value);
        let raw = format!("{:.precision$}", value.abs());
        let negative = value < 0.0 && raw.bytes().any(|byte| (b'1'..=b'9').contains(&byte));
        let mut out = self.prefix.clone();
        if negative {
            out.push('-');
        }
        let (whole, decimal) = raw.split_once('.').unwrap_or((&raw, ""));
        for (index, digit) in whole.chars().enumerate() {
            if index != 0
                && (whole.len() - index).is_multiple_of(3)
                && let Some(separator) = self.group
            {
                out.push(separator);
            }
            out.push(digit);
        }
        if !decimal.is_empty() {
            out.push(self.decimal);
            out.push_str(decimal);
        }
        out.push_str(&self.suffix);
        out
    }
}

fn finite(value: f64) -> f64 {
    if value.is_finite() { value } else { 0.0 }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NumberSpec {
    pub(crate) value: f64,
    pub(crate) from: Option<f64>,
    pub(crate) format: NumberFormat,
    pub(crate) options: AnimationOptions,
}

/// Interpolate a numeric target without re-evaluating the component for each frame.
pub struct AnimatedNumber(Node, NumberSpec);

impl AnimatedNumber {
    pub fn new(key: u64, value: f64) -> Self {
        Self(
            Node::label().key(key),
            NumberSpec {
                value: finite(value),
                from: None,
                format: NumberFormat::default(),
                options: AnimationOptions::new(420),
            },
        )
    }

    /// Start the first presentation at this value. Later updates start at the visible value.
    pub fn from(mut self, value: f64) -> Self {
        self.1.from = Some(finite(value));
        self
    }
    pub fn format(mut self, format: NumberFormat) -> Self {
        self.1.format = format;
        self
    }
    pub fn options(mut self, options: AnimationOptions) -> Self {
        self.1.options = options;
        self
    }
}

impl From<AnimatedNumber> for Node {
    fn from(number: AnimatedNumber) -> Self {
        let AnimatedNumber(mut node, specification) = number;
        node.text = specification.format.format(specification.value);
        node.number_motion = Some(alloc::boxed::Box::new(specification));
        node
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RingSpec {
    pub(crate) stroke: f32,
    pub(crate) track: ColorRole,
    pub(crate) options: AnimationOptions,
}

/// Circular progress with an animated value or a spinning indeterminate arc.
pub struct ProgressRing(Node, RingSpec);

impl ProgressRing {
    pub fn new(key: u64) -> Self {
        Self(
            Node::progress_ring()
                .key(key)
                .width(46.0)
                .height(46.0)
                .color_role(ColorRole::Accent),
            RingSpec {
                stroke: 4.0,
                track: ColorRole::Control,
                options: AnimationOptions::new(350),
            },
        )
    }

    pub fn size(mut self, diameter: f32) -> Self {
        let diameter = positive(diameter, 46.0);
        self.0 = self.0.width(diameter).height(diameter);
        self
    }

    pub fn stroke(mut self, width: f32) -> Self {
        self.1.stroke = positive(width, 4.0);
        self
    }
    pub fn label(mut self, value: impl Into<String>) -> Self {
        self.0 = self.0.accessible_name(value);
        self
    }
    pub fn color(mut self, role: ColorRole) -> Self {
        self.0 = self.0.color_role(role);
        self
    }
    pub fn track(mut self, role: ColorRole) -> Self {
        self.1.track = role;
        self
    }
    pub fn options(mut self, options: AnimationOptions) -> Self {
        self.1.options = options;
        self
    }

    pub fn value(mut self, fraction: f32) -> Self {
        self.0.style.progress = fraction.is_finite().then(|| fraction.clamp(0.0, 1.0));
        self
    }

    pub fn indeterminate(mut self) -> Self {
        self.0.style.progress = None;
        self
    }
}

fn positive(value: f32, fallback: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        fallback
    }
}

impl From<ProgressRing> for Node {
    fn from(ring: ProgressRing) -> Self {
        let ProgressRing(mut node, specification) = ring;
        node.ring = Some(specification);
        node
    }
}

impl RingSpec {
    pub(crate) fn paint(
        self,
        area: Rect,
        color: Color,
        theme: Theme,
        offset: f32,
        fraction: f32,
        canvas: &mut dyn Canvas,
    ) {
        let diameter = area.width.min(area.height);
        let stroke = self.stroke.min(diameter * 0.5);
        let radius = (diameter - stroke) / 2.0;
        let center = Point::new(area.x + area.width * 0.5, area.y + area.height * 0.5);
        let circle = |start: f32, fraction: f32| -> Vec<Point> {
            let count = (fraction * 72.0) as u32 + 1;
            (0..=count)
                .map(|index| {
                    let angle = (start + fraction * index as f32 / count as f32 - 0.25) * TAU;
                    Point::new(
                        center.x + math::cos(angle) * radius,
                        center.y + math::sin(angle) * radius,
                    )
                })
                .collect()
        };
        canvas.stroke_path(&circle(0.0, 1.0), stroke, self.track.resolve(theme));
        if fraction > 0.0 {
            canvas.stroke_path(&circle(offset, fraction.min(1.0)), stroke, color);
        }
    }
}
