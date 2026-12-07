use alloc::{collections::BTreeMap, format, string::ToString, vec::Vec};
use core::f64::consts::{FRAC_PI_2, TAU};

use ffcrate::{Graphic, Point, Rect, TextAnchor};

use super::*;
use crate::{
    geometry::{dot, fit_text, radial},
    scales::number,
    stats::sqrt,
};

impl Sankey<'_> {
    fn nodes_by_id(&self) -> BTreeMap<u64, FlowNode<'_>> {
        self.nodes.iter().map(|&node| (node.id, node)).collect()
    }

    fn valid_links<'a>(
        &'a self,
        nodes: &'a BTreeMap<u64, FlowNode<'_>>,
    ) -> impl Iterator<Item = FlowLink> + 'a {
        self.links.iter().copied().filter(|link| {
            link.value.is_finite()
                && link.value > 0.0
                && nodes
                    .get(&link.source)
                    .zip(nodes.get(&link.target))
                    .is_some_and(|(a, b)| a.column < b.column)
        })
    }

    pub(super) fn draw(&self, frame: &mut ChartFrame) {
        let nodes = self.nodes_by_id();
        let links: Vec<_> = self.valid_links(&nodes).collect();
        if links.is_empty() {
            return;
        }
        let mut totals: BTreeMap<u64, (f64, f64)> = BTreeMap::new();
        let mut columns: BTreeMap<u16, Vec<u64>> = BTreeMap::new();
        for link in &links {
            totals.entry(link.source).or_default().1 += link.value;
            totals.entry(link.target).or_default().0 += link.value;
        }
        for node in self
            .nodes
            .iter()
            .filter(|node| totals.contains_key(&node.id))
        {
            columns.entry(node.column).or_default().push(node.id);
        }
        let value = |node| {
            totals
                .get(&node)
                .map_or(0.0, |&(incoming, outgoing)| incoming.max(outgoing))
        };
        let box_ = Rect::new(
            50.0,
            16.0,
            (frame.size.width - 100.0).max(20.0),
            frame.size.height - 32.0,
        );
        let gap = (box_.height / columns.values().map(Vec::len).max().unwrap_or(1) as f32 * 0.25)
            .min(14.0);
        let scale = columns.values().fold(f64::INFINITY, |scale, column| {
            let incoming: f64 = column.iter().map(|node| value(*node)).sum();
            scale.min(
                f64::from(box_.height - gap * column.len().saturating_sub(1) as f32) / incoming,
            )
        });
        if !scale.is_finite() || scale <= 0.0 {
            return;
        }
        let bar_width = 13.0;
        let mut blocks = BTreeMap::new();
        for (index, column) in columns.values().enumerate() {
            let color = frame.colors.series(index);
            let x = box_.x
                + box_.width * index as f32 / columns.len().saturating_sub(1).max(1) as f32
                - bar_width / 2.;
            let height = column
                .iter()
                .map(|&node| (value(node) * scale) as f32)
                .sum::<f32>()
                + gap * column.len().saturating_sub(1) as f32;
            let mut y = box_.y + (box_.height - height).max(0.0) / 2.;
            for &node in column {
                let size = (value(node) * scale) as f32;
                let bounds = Rect::new(x, y, bar_width, size);
                blocks.insert(node, (bounds, color));
                y += size + gap;
            }
        }
        let mut offsets: BTreeMap<u64, (f32, f32)> = BTreeMap::new();
        for link in links {
            let Some((&(from, color), &(to, _))) =
                blocks.get(&link.source).zip(blocks.get(&link.target))
            else {
                continue;
            };
            let height = (link.value * scale) as f32;
            let outbound = &mut offsets.entry(link.source).or_default().1;
            let a = Point::new(from.x + from.width, from.y + *outbound);
            *outbound += height;
            let inbound = &mut offsets.entry(link.target).or_default().0;
            let b = Point::new(to.x, to.y + *inbound);
            *inbound += height;
            let curve = |index: i32, bottom: bool| {
                let t = index as f32 / 24.0;
                let ease = t * t * (3.0 - 2.0 * t);
                Point::new(
                    a.x + (b.x - a.x) * t,
                    a.y + (b.y - a.y) * ease + if bottom { height } else { 0.0 },
                )
            };
            let region: Vec<_> = (0..=24)
                .map(|i| curve(i, false))
                .chain((0..=24).rev().map(|i| curve(i, true)))
                .collect();
            frame.push(Graphic::polygon(
                region.iter().copied(),
                color.with_alpha(110),
                None,
            ));
            let at = curve(12, false);
            let label = format!(
                "{} → {}",
                nodes[&link.source].name, nodes[&link.target].name
            );
            target(
                frame,
                MarkId::new(1, link.id),
                "Flow",
                label,
                number(link.value),
                Point::new(at.x, at.y + height / 2.),
                color,
                Region::Shape(region),
            );
        }
        for (id, (bounds, color)) in blocks {
            frame.push(Graphic::Rect {
                bounds,
                radius: 1.5,
                fill: color,
            });
            let center = Point::new(
                bounds.x + bounds.width / 2.0,
                bounds.y + bounds.height / 2.0,
            );
            let left = center.x > frame.size.width * 0.55;
            let x = if left {
                bounds.x - 4.0
            } else {
                bounds.x + bounds.width + 4.0
            };
            if bounds.height > 13.0 {
                frame.labels(
                    Point::new(x, center.y),
                    fit_text(nodes[&id].name, 116.0, 11.0),
                    if left {
                        TextAnchor::End
                    } else {
                        TextAnchor::Start
                    },
                );
            }
            target(
                frame,
                MarkId::new(2, id),
                "Stages",
                nodes[&id].name,
                number(value(id)),
                center,
                color,
                Region::Rect(bounds),
            );
        }
    }

    pub(super) fn rows(&self, output: &mut Vec<DataRow>) {
        let nodes = self.nodes_by_id();
        for link in self.valid_links(&nodes) {
            output.push(DataRow::new(
                nodes[&link.source].name,
                nodes[&link.target].name,
                link.value.to_string(),
                "Flow",
            ));
        }
    }
}

impl Network<'_> {
    pub(super) fn draw(&self, frame: &mut ChartFrame, state: &ChartState) {
        let visible: Vec<_> = self
            .nodes
            .iter()
            .filter(|node| state.is_visible(node.id))
            .collect();
        if visible.is_empty() {
            return;
        }
        let center = Point::new(frame.size.width / 2.0, frame.size.height / 2.0);
        let radius = (frame.size.width.min(frame.size.height) / 2.0 - 29.0).max(13.0);
        let room = Rect::new(
            26.0,
            22.0,
            frame.size.width - 52.0,
            frame.size.height - 44.0,
        );
        let max_weight = visible
            .iter()
            .map(|node| node.weight)
            .filter(|value| value.is_finite())
            .fold(1.0_f32, f32::max);
        let mut positions = BTreeMap::new();
        for (index, node) in visible.iter().enumerate() {
            let point = node
                .position
                .filter(|point| point.x.is_finite() && point.y.is_finite())
                .map_or_else(
                    || {
                        radial(
                            center,
                            radius,
                            -FRAC_PI_2 + TAU * index as f64 / visible.len() as f64,
                        )
                    },
                    |point| {
                        Point::new(
                            room.x + point.x.clamp(0.0, 1.0) * room.width,
                            room.y + point.y.clamp(0.0, 1.0) * room.height,
                        )
                    },
                );
            positions.insert(node.id, point);
        }
        for edge in self
            .links
            .iter()
            .filter(|edge| edge.weight.is_finite() && edge.weight > 0.0)
        {
            if let Some((&from, &to)) = positions.get(&edge.source).zip(positions.get(&edge.target))
            {
                frame.line(
                    from,
                    to,
                    frame.colors.axis.with_alpha(115),
                    edge.weight.clamp(1.0, 6.0),
                );
            }
        }
        for (index, &node) in visible.iter().enumerate() {
            let point = positions[&node.id];
            let color = node.color.unwrap_or_else(|| frame.colors.series(index));
            let radius = 5.0 + 13.0 * sqrt(f64::from(node.weight.max(0.0) / max_weight)) as f32;
            frame.push(dot(point, radius, color));
            frame.labels(
                Point::new(point.x, point.y + radius + 9.0),
                fit_text(node.label, 110.0, 11.0),
                TextAnchor::Middle,
            );
            target(
                frame,
                MarkId::new(0, node.id),
                "Network",
                node.label,
                number(f64::from(node.weight)),
                point,
                color,
                Region::Point(radius),
            );
        }
    }

    pub(super) fn rows(&self, output: &mut Vec<DataRow>) {
        let nodes: BTreeMap<_, _> = self
            .nodes
            .iter()
            .map(|node| (node.id, node.label))
            .collect();
        for node in self.nodes {
            output.push(DataRow::new(
                "Nodes",
                node.label,
                node.weight.to_string(),
                "",
            ));
        }
        for edge in self.links {
            if let Some((&from, &to)) = nodes.get(&edge.source).zip(nodes.get(&edge.target)) {
                output.push(DataRow::new(from, to, edge.weight.to_string(), "Link"));
            }
        }
    }
}
