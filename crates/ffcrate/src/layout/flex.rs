use alloc::vec::Vec;
use core::ops::Range;

use crate::{Axis, Basis, Distribution, FlexWrap, Node, Rect, Size};

use super::{Children, Measure, UNBOUNDED, align_in, axes, baseline, distribute, oriented};

struct Item {
    measured: Size,
    basis: f32,
    main: f32,
    grow: f32,
    shrink: f32,
    cross: f32,
}

struct Line {
    items: Range<usize>,
    used: f32,
    cross: f32,
}

fn gaps(node: &Node) -> (f32, f32) {
    let row = node.style.row_gap();
    let column = node.style.column_gap();
    match node.style.direction.axis() {
        Axis::Horizontal => (column, row),
        Axis::Vertical => (row, column),
    }
}

fn plan(
    node: &Node,
    children: &Children<'_>,
    area: Size,
    layout: &mut Measure<'_>,
) -> (Vec<Item>, Vec<Line>) {
    let style = &node.style;
    let axis = style.direction.axis();
    let (space, _) = axes(axis, area);
    let (gap, _) = gaps(node);
    let mut items = Vec::with_capacity(node.children.len());
    let mut lines = Vec::new();
    let mut line = Line {
        items: 0..0,
        used: 0.0,
        cross: 0.0,
    };
    for child in children.iter() {
        let measured = layout.measure(child, area);
        let (natural, cross) = axes(axis, measured);
        let basis = match child.style.basis {
            Basis::Pixels(length) => length,
            Basis::Percent(percent) if space < UNBOUNDED => space * percent / 100.0,
            _ => natural,
        };
        let mut separation = if line.items.is_empty() { 0.0 } else { gap };
        if style.flex_wrap != FlexWrap::NoWrap
            && !line.items.is_empty()
            && line.used + separation + basis > space
        {
            lines.push(line);
            let start = items.len();
            line = Line {
                items: start..start,
                used: 0.0,
                cross: 0.0,
            };
            separation = 0.0;
        }
        line.used += separation + basis;
        line.items.end += 1;
        items.push(Item {
            measured,
            basis,
            main: basis,
            grow: child.style.flex,
            shrink: child.style.shrink,
            cross,
        });
    }
    if !line.items.is_empty() {
        lines.push(line);
    }
    (items, lines)
}

fn sizes(items: &mut [Item], free: f32) {
    if free >= 0.0 {
        let factor = free / items.iter().map(|item| item.grow).sum::<f32>().max(1.0);
        for item in items {
            item.main += item.grow * factor;
        }
        return;
    }
    let mut deficit = -free * items.iter().map(|item| item.shrink).sum::<f32>().min(1.0);
    while deficit > 0.0 {
        let weight = items
            .iter()
            .map(|item| item.main * item.shrink)
            .sum::<f32>();
        if weight == 0.0 {
            break;
        }
        let factor = deficit / weight;
        let mut hit_floor = false;
        for item in items.iter_mut() {
            if item.main > 0.0 && factor * item.shrink >= 1.0 {
                deficit -= item.main;
                item.main = 0.0;
                hit_floor = true;
            }
        }
        if !hit_floor {
            for item in items {
                item.main *= (1.0 - factor * item.shrink).max(0.0);
            }
            break;
        }
    }
}

fn remeasure(
    axis: Axis,
    children: &Children<'_>,
    items: &mut [Item],
    indices: Range<usize>,
    cross: f32,
    layout: &mut Measure<'_>,
) {
    if axis != Axis::Horizontal {
        return;
    }
    for (item, child) in items[indices.clone()]
        .iter_mut()
        .zip(indices.map(|index| children.get(index)))
    {
        if item.main != item.measured.width && (child.style.wrap || !child.children.is_empty()) {
            item.cross = layout
                .measure_in(child, Size::new(item.main, cross), Some(axis))
                .height;
        }
    }
}

pub(super) fn measure(
    node: &Node,
    children: &Children<'_>,
    area: Size,
    layout: &mut Measure<'_>,
) -> Size {
    let axis = node.style.direction.axis();
    let (space, cross_space) = axes(axis, area);
    let (gap, cross_gap) = gaps(node);
    let (mut items, lines) = plan(node, children, area, layout);
    let mut main: f32 = 0.0;
    let mut cross = cross_gap * lines.len().saturating_sub(1) as f32;
    for line in lines {
        let group = &mut items[line.items.clone()];
        let gaps = gap * group.len().saturating_sub(1) as f32;
        let intrinsic = group
            .iter()
            .map(|item| {
                if item.basis == 0.0 && item.grow > 0.0 {
                    axes(axis, item.measured).0
                } else {
                    item.basis
                }
            })
            .sum::<f32>()
            + gaps;
        main = main.max(intrinsic);
        let target = if node.style.width.is_some() && axis == Axis::Horizontal {
            space
        } else {
            intrinsic.min(space)
        };
        sizes(group, target - line.used);
        remeasure(
            axis,
            children,
            &mut items,
            line.items.clone(),
            cross_space,
            layout,
        );
        cross += items[line.items]
            .iter()
            .map(|item| item.cross)
            .fold(0.0, f32::max);
    }
    oriented(axis, main, cross)
}

pub(super) fn flow(
    node: &Node,
    children: &Children<'_>,
    area: Rect,
    layout: &mut Measure<'_>,
) -> Vec<Rect> {
    let style = &node.style;
    let axis = style.direction.axis();
    let available = Size::new(area.width, area.height);
    let (main, cross) = axes(axis, available);
    let (gap, cross_gap) = gaps(node);
    let (mut items, mut lines) = plan(node, children, available, layout);
    if lines.is_empty() {
        return Vec::new();
    }
    for line in &mut lines {
        sizes(&mut items[line.items.clone()], main - line.used);
        remeasure(
            axis,
            children,
            &mut items,
            line.items.clone(),
            cross,
            layout,
        );
        line.used = items[line.items.clone()]
            .iter()
            .map(|item| item.main)
            .sum::<f32>()
            + gap * line.items.len().saturating_sub(1) as f32;
        line.cross = items[line.items.clone()]
            .iter()
            .map(|item| item.cross)
            .fold(0.0, f32::max);
    }
    let mut line_offset = 0.0;
    let mut separation = cross_gap;
    if style.flex_wrap == FlexWrap::NoWrap {
        lines[0].cross = cross;
    } else {
        let used =
            lines.iter().map(|line| line.cross).sum::<f32>() + cross_gap * (lines.len() - 1) as f32;
        let extra = cross - used;
        if matches!(
            style.align_content,
            Distribution::Stretch | Distribution::Normal
        ) {
            let addition = extra.max(0.0) / lines.len() as f32;
            for line in &mut lines {
                line.cross += addition;
            }
        } else {
            let (offset, between) = distribute(style.align_content, extra, lines.len());
            line_offset = offset;
            separation += between;
        }
    }
    let mut rects = Vec::with_capacity(items.len());
    for line in lines {
        let mut first_baseline = 0.0_f32;
        let mut last_baseline = 0.0_f32;
        if axis == Axis::Horizontal {
            for index in line.items.clone() {
                let child = children.get(index);
                let height = items[index].cross;
                match child.style.align_self.unwrap_or(style.align) {
                    crate::Align::Baseline => {
                        first_baseline = first_baseline.max(baseline(child, height, false))
                    }
                    crate::Align::BaselineLast => {
                        last_baseline = last_baseline.max(height - baseline(child, height, true))
                    }
                    _ => {}
                }
            }
        }
        let (mut offset, between) = distribute(style.justify, main - line.used, line.items.len());
        for (item, child) in items[line.items.clone()]
            .iter()
            .zip(line.items.map(|index| children.get(index)))
        {
            let explicit = match axis {
                Axis::Horizontal => child.style.height.is_some(),
                Axis::Vertical => child.style.width.is_some(),
            };
            let align = child.style.align_self.unwrap_or(style.align);
            let (cross_offset, cross_size) = align_in(align, explicit, item.cross, line.cross);
            let cross_offset = match (axis, align) {
                (Axis::Horizontal, crate::Align::Baseline) => {
                    first_baseline - baseline(child, cross_size, false)
                }
                (Axis::Horizontal, crate::Align::BaselineLast) => {
                    line.cross - last_baseline - baseline(child, cross_size, true)
                }
                _ => cross_offset,
            };
            let main_start = if style.direction.reversed() {
                main - offset - item.main
            } else {
                offset
            };
            let cross_start = line_offset + cross_offset;
            let cross_start = if style.flex_wrap == FlexWrap::WrapReverse {
                cross - cross_start - cross_size
            } else {
                cross_start
            };
            let position = oriented(axis, main_start, cross_start);
            let size = oriented(axis, item.main, cross_size);
            rects.push(Rect::new(
                area.x + position.width,
                area.y + position.height,
                size.width,
                size.height,
            ));
            offset += item.main + gap + between;
        }
        line_offset += line.cross + separation;
    }
    rects
}
