use alloc::vec::Vec;

use crate::{Canvas, Color, Node, Point, Rect, layout};

/// A color at a position along a gradient, where zero is its start.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct GradientStop {
    pub offset: f32,
    pub color: Color,
}

impl GradientStop {
    pub const fn new(offset: f32, color: Color) -> Self {
        Self { offset, color }
    }
}

/// A linear gradient drawn behind a View's children. Points are fractions of the view.
#[derive(Clone, Debug, PartialEq)]
pub struct LinearGradient {
    pub(crate) start: Point,
    pub(crate) end: Point,
    pub(crate) stops: Vec<GradientStop>,
}

impl LinearGradient {
    /// Distribute colors evenly along a vertical gradient.
    pub fn new(colors: impl IntoIterator<Item = Color>) -> Self {
        let mut stops: Vec<_> = colors
            .into_iter()
            .map(|color| GradientStop::new(0.0, color))
            .collect();
        let last = stops.len().saturating_sub(1).max(1) as f32;
        for (index, stop) in stops.iter_mut().enumerate() {
            stop.offset = index as f32 / last;
        }
        Self::with_stops(stops)
    }

    pub fn with_stops(stops: impl IntoIterator<Item = GradientStop>) -> Self {
        let mut stops: Vec<_> = stops.into_iter().collect();
        for stop in &mut stops {
            stop.offset = fraction(stop.offset);
        }
        stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        Self {
            start: Point::new(0.5, 0.0),
            end: Point::new(0.5, 1.0),
            stops,
        }
    }

    pub fn start(mut self, point: Point) -> Self {
        self.start = Point::new(fraction(point.x), fraction(point.y));
        self
    }

    pub fn end(mut self, point: Point) -> Self {
        self.end = Point::new(fraction(point.x), fraction(point.y));
        self
    }

    /// Apply explicit stop locations to the existing colors.
    /// A missing, unordered or invalid location leaves the original stops in place.
    pub fn locations(mut self, locations: &[f32]) -> Self {
        if locations.len() == self.stops.len()
            && locations
                .iter()
                .all(|location| (0.0..=1.0).contains(location))
            && locations.windows(2).all(|pair| pair[0] <= pair[1])
        {
            for (stop, &offset) in self.stops.iter_mut().zip(locations) {
                stop.offset = offset;
            }
        }
        self
    }

    pub(crate) fn paint(&self) -> GradientPaint<'_> {
        GradientPaint {
            start: self.start,
            end: self.end,
            stops: &self.stops,
            opacity: 1.0,
        }
    }
}

impl From<LinearGradient> for Node {
    fn from(gradient: LinearGradient) -> Self {
        Node::view().gradient(gradient)
    }
}

/// Borrowed gradient geometry for a Canvas implementation.
#[derive(Clone, Copy, Debug)]
pub struct GradientPaint<'a> {
    pub start: Point,
    pub end: Point,
    pub stops: &'a [GradientStop],
    pub opacity: f32,
}

fn fraction(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn faded(color: Color, opacity: f32) -> Color {
    color.with_alpha((f32::from(color.a) * opacity + 0.5) as u8)
}

fn sample(from: GradientStop, to: GradientStop, time: f32, opacity: f32) -> Color {
    let a = f32::from(from.color.a) * (1.0 - time);
    let b = f32::from(to.color.a) * time;
    let alpha = a + b;
    if alpha == 0.0 {
        return Color::TRANSPARENT;
    }
    let channel = |from, to| ((f32::from(from) * a + f32::from(to) * b) / alpha + 0.5) as u8;
    Color::rgba(
        channel(from.color.r, to.color.r),
        channel(from.color.g, to.color.g),
        channel(from.color.b, to.color.b),
        (alpha * opacity + 0.5) as u8,
    )
}

/// Approximate gradients with clipped bands on small Canvas hosts.
pub(crate) fn paint(
    canvas: &mut (impl Canvas + ?Sized),
    area: Rect,
    radius: f32,
    gradient: GradientPaint<'_>,
) {
    if !area.visible() || gradient.opacity <= 0.0 {
        return;
    }
    let Some(&first) = gradient.stops.first() else {
        return;
    };
    let last = *gradient.stops.last().unwrap();
    let direction = gradient.end.delta(gradient.start);
    let length_squared = direction.x * direction.x + direction.y * direction.y;
    if gradient.stops.len() == 1 || length_squared < f32::EPSILON {
        canvas.fill(area, faded(last.color, gradient.opacity), radius);
        return;
    }
    let position = |point: Point| {
        let delta = point.delta(gradient.start);
        (delta.x * direction.x + delta.y * direction.y) / length_squared
    };
    let corners = [
        Point::new(0.0, 0.0),
        Point::new(1.0, 0.0),
        Point::new(1.0, 1.0),
        Point::new(0.0, 1.0),
    ];
    let (minimum, maximum) = corners
        .iter()
        .copied()
        .map(position)
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), value| {
            (lo.min(value), hi.max(value))
        });
    let point =
        |unit: Point| Point::new(area.x + area.width * unit.x, area.y + area.height * unit.y);
    canvas.push_rounded_clip(area, radius);
    let mut band = |low: f32, high: f32, color: Color| {
        if high <= low || color.a == 0 {
            return;
        }
        if direction.x == 0.0 {
            let a = area.y + area.height * (gradient.start.y + low * direction.y).clamp(0.0, 1.0);
            let b = area.y + area.height * (gradient.start.y + high * direction.y).clamp(0.0, 1.0);
            canvas.fill(
                Rect::new(area.x, a.min(b), area.width, (b - a).abs()),
                color,
                0.0,
            );
        } else if direction.y == 0.0 {
            let a = area.x + area.width * (gradient.start.x + low * direction.x).clamp(0.0, 1.0);
            let b = area.x + area.width * (gradient.start.x + high * direction.x).clamp(0.0, 1.0);
            canvas.fill(
                Rect::new(a.min(b), area.y, (b - a).abs(), area.height),
                color,
                0.0,
            );
        } else {
            let mut lower = [Point::default(); 8];
            let mut upper = [Point::default(); 8];
            let count = clip(&corners, &mut lower, |p| position(p) - low);
            let count = clip(&lower[..count], &mut upper, |p| high - position(p));
            for vertex in &mut upper[..count] {
                *vertex = point(*vertex);
            }
            canvas.fill_polygon(&upper[..count], color);
        }
    };
    band(
        minimum,
        first.offset.min(maximum),
        faded(first.color, gradient.opacity),
    );
    let extent = (area.width * direction.x.abs() + area.height * direction.y.abs()).max(1.0);
    for pair in gradient.stops.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let low = from.offset.max(minimum);
        let high = to.offset.min(maximum);
        if high <= low {
            continue;
        }
        let bands = layout::round_up((high - low) * extent).clamp(1, 96);
        let step = (high - low) / bands as f32;
        for index in 0..bands {
            let start = low + step * index as f32;
            let end = if index + 1 == bands {
                high
            } else {
                start + step
            };
            let time = ((start + end) * 0.5 - from.offset) / (to.offset - from.offset);
            band(start, end, sample(from, to, time, gradient.opacity));
        }
    }
    band(
        last.offset.max(minimum),
        maximum,
        faded(last.color, gradient.opacity),
    );
    canvas.pop_clip();
}

fn clip(input: &[Point], output: &mut [Point; 8], distance: impl Fn(Point) -> f32) -> usize {
    let mut count = 0;
    let Some(&last) = input.last() else { return 0 };
    let mut previous = last;
    let mut before = distance(previous);
    for &point in input {
        let after = distance(point);
        if (before < 0.0) != (after < 0.0) {
            let t = before / (before - after);
            output[count] = Point::new(
                previous.x + (point.x - previous.x) * t,
                previous.y + (point.y - previous.y) * t,
            );
            count += 1;
        }
        if after >= 0.0 {
            output[count] = point;
            count += 1;
        }
        previous = point;
        before = after;
    }
    count
}
