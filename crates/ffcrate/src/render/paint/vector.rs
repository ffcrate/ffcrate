#[cfg(not(target_has_atomic = "ptr"))]
use alloc::rc::Rc as SharedPaths;
#[cfg(target_has_atomic = "ptr")]
use alloc::sync::Arc as SharedPaths;
use alloc::vec::Vec;

use crate::{Canvas, Color, Node, Point, Rect, Size, Timing, animation::fingerprint};

/// A contiguous, pre-flattened outline with cached distances for stroke reveal.
#[derive(Clone, Debug, PartialEq)]
pub struct VectorPath {
    pub(crate) points: Vec<Point>,
    lengths: Vec<f32>,
    signature: u64,
}

impl VectorPath {
    pub fn new(points: impl IntoIterator<Item = Point>) -> Self {
        let mut outline = Vec::new();
        let mut lengths = Vec::new();
        let mut distance = 0.0;
        for point in points {
            if !point.x.is_finite() || !point.y.is_finite() {
                continue;
            }
            if let Some(&before) = outline.last() {
                let next = distance + point.distance(before);
                if next <= distance || !next.is_finite() {
                    continue;
                }
                distance = next;
            }
            outline.push(point);
            lengths.push(distance);
        }
        let points = outline;
        let signature = fingerprint(
            points
                .iter()
                .flat_map(|point| [point.x, point.y].map(|value| u64::from(value.to_bits()))),
        );
        Self {
            points,
            lengths,
            signature,
        }
    }

    pub fn length(&self) -> f32 {
        self.lengths.last().copied().unwrap_or(0.0)
    }

    /// Return the point at a fraction of the length of the outline.
    pub fn point_at(&self, progress: f32) -> Option<Point> {
        self.sample(progress).map(|(_, point)| point)
    }

    fn sample(&self, progress: f32) -> Option<(usize, Point)> {
        let first = *self.points.first()?;
        if !progress.is_finite() || progress <= 0.0 || self.length() == 0.0 {
            return Some((0, first));
        }
        if progress >= 1.0 {
            return Some((self.points.len() - 1, *self.points.last().unwrap()));
        }
        let target = progress * self.length();
        let next = self
            .lengths
            .partition_point(|length| *length < target)
            .clamp(1, self.points.len() - 1);
        let (from, to) = (self.points[next - 1], self.points[next]);
        let fraction =
            (target - self.lengths[next - 1]) / (self.lengths[next] - self.lengths[next - 1]);
        Some((
            next,
            Point::new(
                from.x + (to.x - from.x) * fraction,
                from.y + (to.y - from.y) * fraction,
            ),
        ))
    }
}

/// A scalable set of stroked outlines with an optional draw-on animation.
#[derive(Clone, Debug, PartialEq)]
pub struct Vector {
    pub(crate) size: Size,
    pub(crate) paths: SharedPaths<Vec<VectorPath>>,
    pub(crate) stroke: f32,
    pub(crate) timing: Option<Timing>,
    pub(crate) revision: u64,
    pub(crate) progress: f32,
}

impl Vector {
    pub fn new(size: Size) -> Self {
        let dimension = |value: f32| {
            if value.is_finite() {
                value.max(1.0)
            } else {
                1.0
            }
        };
        Self {
            size: Size::new(dimension(size.width), dimension(size.height)),
            paths: SharedPaths::default(),
            stroke: 2.0,
            timing: None,
            revision: 0,
            progress: 1.0,
        }
    }

    pub fn paths(mut self, paths: impl IntoIterator<Item = VectorPath>) -> Self {
        SharedPaths::make_mut(&mut self.paths).extend(paths);
        self
    }

    pub fn stroke(mut self, width: f32) -> Self {
        self.stroke = if width.is_finite() {
            width.max(0.0)
        } else {
            0.0
        };
        self
    }

    /// Reveal each outline at the same fraction of its length.
    pub fn draw(mut self, timing: Timing) -> Self {
        self.timing = Some(timing);
        self
    }

    pub fn replay(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    pub(crate) fn signature(&self, timing: Timing) -> u64 {
        fingerprint(
            [timing.signature(), self.revision]
                .into_iter()
                .chain(self.paths.iter().map(|path| path.signature)),
        )
    }

    pub(crate) fn paint(&self, canvas: &mut dyn Canvas, area: Rect, color: Color) {
        if self.stroke <= 0.0 || self.progress <= 0.0 {
            return;
        }
        let scale = (area.width / self.size.width).min(area.height / self.size.height);
        let origin = Point::new(
            area.x + (area.width - self.size.width * scale) / 2.0,
            area.y + (area.height - self.size.height * scale) / 2.0,
        );
        let transform =
            |point: Point| Point::new(origin.x + point.x * scale, origin.y + point.y * scale);
        let mut points = Vec::new();
        for path in self.paths.iter() {
            if let Some((count, end)) = path.sample(self.progress)
                && count != 0
            {
                points.clear();
                points.extend(path.points[..count].iter().copied().map(transform));
                points.push(transform(end));
                canvas.stroke_path(&points, self.stroke * scale, color);
            }
        }
    }
}

impl From<Vector> for Node {
    fn from(vector: Vector) -> Self {
        Self::vector(vector)
    }
}
