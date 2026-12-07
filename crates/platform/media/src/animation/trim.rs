//! Slice flattened contours by traveled length before applying fill and stroke.
use alloc::{string::String, vec::Vec};
use core::fmt::Write as _;
use ffcrate_image::svg::path::{self, Path, Point};

use super::Error;

pub(super) fn geometry(
    data: &str,
    from: f64,
    to: f64,
    turns: f64,
    sequential: bool,
) -> Result<String, Error> {
    let span = (to - from).abs();
    if span >= 1.0 {
        return Ok(String::from(data));
    }
    let mut output = String::new();
    if span <= f64::EPSILON {
        return Ok(output);
    }
    let start = (from.min(to) + turns).rem_euclid(1.0);
    let end = start + span;
    let ranges = [(start, end.min(1.0)), (0.0, (end - 1.0).max(0.0))];
    let paths = path::parse(data).map_err(|_| Error::Decode)?;
    let contours = paths.into_iter().map(Contour::new).collect::<Vec<_>>();
    let total: f64 = contours.iter().map(Contour::total).sum();
    for (from, to) in ranges {
        if from >= to {
            continue;
        }
        let mut offset = 0.0;
        for contour in &contours {
            let length = if sequential { total } else { contour.total() };
            contour.write_slice(
                (from * length - offset).max(0.0),
                (to * length - offset).min(contour.total()),
                &mut output,
            );
            if sequential {
                offset += contour.total();
            }
        }
    }
    Ok(output)
}

struct Contour {
    points: Vec<Point>,
    offsets: Vec<f64>,
    closed: bool,
}

impl Contour {
    fn new(mut path: Path) -> Self {
        if path.closed && path.points.first() != path.points.last() {
            path.points.push(path.points[0]);
        }
        let mut offsets = Vec::with_capacity(path.points.len());
        offsets.push(0.0);
        let mut length = 0.0;
        for segment in path.points.windows(2) {
            length += (segment[1].0 - segment[0].0).hypot(segment[1].1 - segment[0].1);
            offsets.push(length);
        }
        Self {
            points: path.points,
            offsets,
            closed: path.closed,
        }
    }

    fn total(&self) -> f64 {
        self.offsets.last().copied().unwrap_or(0.0)
    }

    fn write_slice(&self, from: f64, to: f64, output: &mut String) {
        if from >= to {
            return;
        }
        let mut drawn = false;
        for (index, edge) in self.offsets.windows(2).enumerate() {
            let a = edge[0];
            let b = edge[1];
            if a >= to {
                break;
            }
            if b <= from || b == a {
                continue;
            }
            let [p, q] = [self.points[index], self.points[index + 1]];
            let sample = |offset: f64| {
                let t = (offset - a) / (b - a);
                (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t)
            };
            if !drawn {
                let (x, y) = sample(a.max(from));
                write!(output, "M{x:.3} {y:.3}").unwrap();
                drawn = true;
            }
            let (x, y) = sample(b.min(to));
            write!(output, "L{x:.3} {y:.3}").unwrap();
        }
        if drawn && self.closed && from == 0.0 && to == self.total() {
            output.push('z');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequential_trim_totals_the_length_of_distinct_contours() {
        assert_eq!(
            geometry("M0 0L10 0M40 0L50 0", 0.25, 0.75, 0.0, true).unwrap(),
            "M5.000 0.000L10.000 0.000M40.000 0.000L45.000 0.000"
        );
        assert_eq!(
            geometry("M0 0L10 0", 0.0, 0.5, 0.75, false).unwrap(),
            "M7.500 0.000L10.000 0.000M0.000 0.000L2.500 0.000"
        );
    }
}
