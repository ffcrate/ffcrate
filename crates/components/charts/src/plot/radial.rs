use alloc::{format, string::ToString, vec::Vec};
use core::f64::consts::{FRAC_PI_2, TAU};

use ffcrate::{Graphic, Point, Rect, Stroke, TextAnchor};

use super::*;
use crate::{
    Scale,
    geometry::{dot, fit_text, radial, text},
    scales::{ceil, number},
};

fn sector(center: Point, radius: f32, inner: f32, start: f64, end: f64) -> Vec<Point> {
    let count = (ceil((end - start).abs() * f64::from(radius) / 4.0) as usize).clamp(2, 220);
    let angle = |index| start + (end - start) * index as f64 / count as f64;
    let mut points: Vec<_> = (0..=count)
        .map(|index| radial(center, radius, angle(index)))
        .collect();
    if inner > 0.0 {
        points.extend(
            (0..=count)
                .rev()
                .map(|index| radial(center, inner, angle(index))),
        );
    } else {
        points.push(center);
    }
    points
}

fn circle(frame: &ChartFrame, inset: f32) -> (Point, f32) {
    (
        Point::new(frame.size.width / 2., frame.size.height / 2.),
        (frame.size.width.min(frame.size.height) / 2. - inset).max(12.),
    )
}

fn positive(value: f64) -> bool {
    value > 0.0 && value.is_finite()
}

impl Pie<'_> {
    pub(super) fn draw(&self, frame: &mut ChartFrame, state: &ChartState) {
        let active = |slice: &&Slice<'_>| positive(slice.value) && state.is_visible(slice.id);
        let total: f64 = self
            .slices
            .iter()
            .filter(active)
            .map(|slice| slice.value)
            .sum();
        let (center, radius) = circle(frame, 12.0);
        let inner = radius * self.hole;
        let mut start = -FRAC_PI_2;
        for (index, slice) in self.slices.iter().enumerate() {
            let color = slice.color.unwrap_or_else(|| frame.colors.series(index));
            frame.legend_entry(slice.id, slice.label, color);
            if !active(&slice) || !positive(total) {
                continue;
            }
            let percent = slice.value / total;
            let end = start + percent * TAU;
            let region = sector(center, radius, inner, start, end);
            let position = radial(center, (radius + inner) / 2., (start + end) / 2.);
            frame.push(Graphic::polygon(
                region.iter().copied(),
                color,
                Some(Stroke::new(frame.colors.background, 1.5)),
            ));
            if percent >= 0.07 {
                let ink = label_color(color);
                frame.push(text(
                    position,
                    format!("{:.0}%", percent * 100.0),
                    12.0,
                    ink,
                    TextAnchor::Middle,
                    true,
                ));
            }
            target(
                frame,
                MarkId::new(slice.id, 0),
                "Share",
                slice.label,
                format!("{} · {:.1}%", number(slice.value), percent * 100.0),
                position,
                color,
                Region::Shape(region),
            );
            start = end;
        }
        if inner > 25.0 {
            frame.push(text(
                center,
                number(total),
                22.0,
                frame.colors.foreground,
                TextAnchor::Middle,
                true,
            ));
        }
    }
}

fn label_color(color: Color) -> Color {
    let light =
        (299 * u32::from(color.r) + 587 * u32::from(color.g) + 114 * u32::from(color.b)) / 1000;
    if light >= 151 {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

pub(super) fn slice_rows(slices: &[Slice<'_>], output: &mut Vec<DataRow>) {
    for slice in slices {
        output.push(DataRow::new(
            "Categories",
            slice.label,
            slice.value.to_string(),
            "",
        ));
    }
}

pub(super) fn funnel(stages: &[Slice<'_>], frame: &mut ChartFrame, state: &ChartState) {
    let active: Vec<_> = stages
        .iter()
        .enumerate()
        .filter(|(_, stage)| positive(stage.value) && state.is_visible(stage.id))
        .collect();
    let max = active
        .iter()
        .map(|(_, stage)| stage.value)
        .fold(0.0_f64, f64::max);
    let center = frame.size.width * 0.5;
    let width = frame.size.width * 0.94;
    let row = (frame.size.height - 16.0) / active.len().max(1) as f32;
    for (index, stage) in stages.iter().enumerate() {
        frame.legend_entry(
            stage.id,
            stage.label,
            stage.color.unwrap_or_else(|| frame.colors.series(index)),
        );
    }
    for (i, &(index, stage)) in active.iter().enumerate() {
        let top = 8.0 + row * i as f32;
        let bottom = top + (row - 3.0).max(1.0);
        let near = (stage.value / max) as f32 * width / 2.0;
        let far = (active
            .get(i + 1)
            .map_or(stage.value * 0.86, |(_, next)| next.value)
            / max) as f32
            * width
            / 2.0;
        let region = alloc::vec![
            Point::new(center - near, top),
            Point::new(center + near, top),
            Point::new(center + far, bottom),
            Point::new(center - far, bottom),
        ];
        let color = stage.color.unwrap_or_else(|| frame.colors.series(index));
        let point = Point::new(center, (top + bottom) / 2.0);
        frame.push(Graphic::polygon(region.iter().copied(), color, None));
        if row > 17.0 && near.min(far) >= 28.0 {
            let label = format!("{} · {}", stage.label, number(stage.value));
            frame.push(text(
                point,
                fit_text(&label, (near + far - 10.0).max(16.0), 12.0),
                12.0,
                label_color(color),
                TextAnchor::Middle,
                true,
            ));
        }
        target(
            frame,
            MarkId::new(stage.id, 0),
            "Stages",
            stage.label,
            number(stage.value),
            point,
            color,
            Region::Shape(region),
        );
    }
}

impl Radar<'_> {
    pub(super) fn draw(&self, frame: &mut ChartFrame, state: &ChartState) {
        if self.spokes.len() < 3 {
            return;
        }
        let (center, radius) = circle(frame, 32.0);
        let angle = |i| -FRAC_PI_2 + TAU * i as f64 / self.spokes.len() as f64;
        for step in 1..=5 {
            let points = (0..=self.spokes.len())
                .map(|i| radial(center, radius * step as f32 / 5., angle(i)));
            frame.push(Graphic::line(points, Stroke::new(frame.colors.grid, 1.0)));
        }
        for (i, &label) in self.spokes.iter().enumerate() {
            let at = radial(center, radius, angle(i));
            frame.line(center, at, frame.colors.grid, 1.0);
            let at = radial(center, radius + 14.0, angle(i));
            let label_width = (at.x.min(frame.size.width - at.x) * 2.0 - 8.0).clamp(22.0, 108.0);
            frame.labels(at, fit_text(label, label_width, 11.0), TextAnchor::Middle);
        }
        for (index, series) in self.series.iter().enumerate() {
            let color = series.color.unwrap_or_else(|| frame.colors.series(index));
            frame.legend_entry(series.id, series.label, color);
            if !state.is_visible(series.id)
                || series.values.len() != self.spokes.len()
                || series.values.iter().any(|n| !n.is_finite())
            {
                continue;
            }
            let region: Vec<_> = series
                .values
                .iter()
                .enumerate()
                .map(|(i, &value)| {
                    let fraction = Scale::Linear
                        .unit(self.domain, value)
                        .unwrap_or(0.0)
                        .clamp(0.0, 1.0) as f32;
                    radial(center, radius * fraction, angle(i))
                })
                .collect();
            frame.push(Graphic::polygon(
                region.iter().copied(),
                color.with_alpha(78),
                Some(Stroke::new(color, 2.0)),
            ));
            for (i, point) in region.into_iter().enumerate() {
                frame.push(dot(point, 3.0, color));
                target(
                    frame,
                    MarkId::new(series.id, i as u64),
                    series.label,
                    self.spokes[i],
                    number(series.values[i]),
                    point,
                    color,
                    Region::Point(8.0),
                );
            }
        }
    }

    pub(super) fn rows(&self, output: &mut Vec<DataRow>) {
        for series in self.series {
            for (&label, value) in self.spokes.iter().zip(series.values) {
                output.push(DataRow::new(series.label, label, value.to_string(), ""));
            }
        }
    }
}

const TREE_DEPTH: usize = 12;

struct Branch<'a> {
    id: u64,
    label: &'a str,
    value: f64,
    children: Vec<Branch<'a>>,
}

impl<'a> Branch<'a> {
    fn load(node: Hierarchy<'a>, depth: usize) -> Option<Self> {
        let children: Vec<_> = if depth >= TREE_DEPTH {
            Vec::new()
        } else {
            node.children
                .iter()
                .filter_map(|&node| Self::load(node, depth + 1))
                .collect()
        };
        let value = if children.is_empty() {
            node.value
        } else {
            children.iter().map(|node| node.value).sum()
        };
        positive(value).then_some(Self {
            id: node.id,
            label: node.label,
            value,
            children,
        })
    }

    fn depth(&self) -> usize {
        1 + self.children.iter().map(Self::depth).max().unwrap_or(0)
    }
}

pub(super) fn tree_rows(nodes: &[Hierarchy<'_>], output: &mut Vec<DataRow>) {
    fn append(nodes: &[Branch<'_>], parent: &str, output: &mut Vec<DataRow>) {
        for branch in nodes {
            output.push(DataRow::new(
                "Hierarchy",
                branch.label,
                branch.value.to_string(),
                parent,
            ));
            append(&branch.children, branch.label, output);
        }
    }
    let branches: Vec<_> = nodes
        .iter()
        .filter_map(|&node| Branch::load(node, 0))
        .collect();
    append(&branches, "", output);
}

fn branches<'a>(
    nodes: &[Hierarchy<'a>],
    frame: &mut ChartFrame,
    state: &ChartState,
) -> Vec<(Branch<'a>, Color)> {
    nodes
        .iter()
        .enumerate()
        .filter_map(|(index, &node)| {
            let branch = Branch::load(node, 0)?;
            let color = frame.colors.series(index);
            frame.legend_entry(branch.id, branch.label, color);
            state.is_visible(branch.id).then_some((branch, color))
        })
        .collect()
}

fn split(bounds: Rect, proportion: f32) -> (Rect, Rect) {
    if bounds.width >= bounds.height {
        let width = bounds.width * proportion;
        (
            Rect::new(bounds.x, bounds.y, width, bounds.height),
            Rect::new(
                bounds.x + width,
                bounds.y,
                bounds.width - width,
                bounds.height,
            ),
        )
    } else {
        let height = bounds.height * proportion;
        (
            Rect::new(bounds.x, bounds.y, bounds.width, height),
            Rect::new(
                bounds.x,
                bounds.y + height,
                bounds.width,
                bounds.height - height,
            ),
        )
    }
}

fn paint_branch(
    frame: &mut ChartFrame,
    branch: &Branch<'_>,
    root: u64,
    bounds: Rect,
    color: Color,
    depth: usize,
) {
    if bounds.width < 2.0 || bounds.height < 2.0 {
        return;
    }
    let bounds = Rect::new(
        bounds.x + 1.0,
        bounds.y + 1.0,
        bounds.width - 2.0,
        bounds.height - 2.0,
    );
    let fill = color.mix(frame.colors.background, (depth as f32 * 0.14).min(0.6));
    frame.push(Graphic::Rect {
        bounds,
        radius: 3.0,
        fill,
    });
    let label_space = if bounds.width > 30.0 && bounds.height > 22.0 {
        16.0
    } else {
        0.0
    };
    let center = if branch.children.is_empty() || label_space == 0.0 {
        Point::new(bounds.x + bounds.width / 2., bounds.y + bounds.height / 2.)
    } else {
        Point::new(bounds.x + bounds.width / 2., bounds.y + label_space / 2.)
    };
    if label_space > 0.0 {
        frame.push(text(
            center,
            fit_text(branch.label, bounds.width - 7.0, 11.0),
            11.0,
            label_color(fill),
            TextAnchor::Middle,
            true,
        ));
    }
    target(
        frame,
        MarkId::new(root, branch.id),
        "Hierarchy",
        branch.label,
        number(branch.value),
        center,
        fill,
        Region::Rect(bounds),
    );
    let mut room = Rect::new(
        bounds.x,
        bounds.y + label_space,
        bounds.width,
        (bounds.height - label_space).max(0.0),
    );
    let mut remaining = branch.value;
    for child in &branch.children {
        let (next, rest) = split(room, (child.value / remaining).clamp(0.0, 1.0) as f32);
        paint_branch(frame, child, root, next, color, depth + 1);
        room = rest;
        remaining = (remaining - child.value).max(f64::MIN_POSITIVE);
    }
}

pub(super) fn treemap(nodes: &[Hierarchy<'_>], frame: &mut ChartFrame, state: &ChartState) {
    let branches = branches(nodes, frame, state);
    let mut total: f64 = branches.iter().map(|(branch, _)| branch.value).sum();
    if !positive(total) {
        return;
    }
    let mut room = Rect::new(3.0, 3.0, frame.size.width - 6.0, frame.size.height - 6.0);
    for (branch, color) in branches {
        let (bounds, rest) = split(room, (branch.value / total).clamp(0.0, 1.0) as f32);
        paint_branch(frame, &branch, branch.id, bounds, color, 0);
        room = rest;
        total = (total - branch.value).max(f64::MIN_POSITIVE);
    }
}

struct Ring {
    center: Point,
    width: f32,
    color: Color,
    root: u64,
}

fn ring_branch(
    frame: &mut ChartFrame,
    branch: &Branch<'_>,
    ring: &Ring,
    depth: usize,
    start: f64,
    end: f64,
) {
    let inner = depth as f32 * ring.width + ring.width * 0.42;
    let outer = inner + ring.width;
    let color = ring
        .color
        .mix(frame.colors.background, (depth as f32 * 0.12).min(0.64));
    let region = sector(ring.center, outer, inner, start, end);
    let at = radial(ring.center, (inner + outer) / 2.0, (start + end) / 2.0);
    frame.push(Graphic::polygon(
        region.iter().copied(),
        color,
        Some(Stroke::new(frame.colors.background, 1.2)),
    ));
    if (end - start) * f64::from((inner + outer) / 2.0) > 39.0 && ring.width > 14.0 {
        frame.push(text(
            at,
            fit_text(branch.label, (end - start) as f32 * inner.max(14.0), 10.0),
            10.0,
            label_color(color),
            TextAnchor::Middle,
            false,
        ));
    }
    target(
        frame,
        MarkId::new(ring.root, branch.id),
        "Hierarchy",
        branch.label,
        number(branch.value),
        at,
        color,
        Region::Shape(region),
    );
    let mut left = start;
    for child in &branch.children {
        let right = (left + (end - start) * (child.value / branch.value)).min(end);
        ring_branch(frame, child, ring, depth + 1, left, right);
        left = right;
    }
}

pub(super) fn sunburst(nodes: &[Hierarchy<'_>], frame: &mut ChartFrame, state: &ChartState) {
    let branches = branches(nodes, frame, state);
    let total: f64 = branches.iter().map(|(node, _)| node.value).sum();
    if !positive(total) {
        return;
    }
    let depth = branches
        .iter()
        .map(|(branch, _)| branch.depth())
        .max()
        .unwrap_or(1);
    let (center, radius) = circle(frame, 10.0);
    let width = radius / (depth as f32 + 0.42);
    let mut angle = -FRAC_PI_2;
    for (branch, color) in branches {
        let end = angle + TAU * branch.value / total;
        ring_branch(
            frame,
            &branch,
            &Ring {
                center,
                width,
                color,
                root: branch.id,
            },
            0,
            angle,
            end,
        );
        angle = end;
    }
}
