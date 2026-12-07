use alloc::{vec, vec::Vec};

use crate::{
    Align, Distribution, Node, Rect, Size, Track,
    style::{GridAxis, GridLine},
};

use super::{Children, Measure, UNBOUNDED, align_in, baseline, distribute};

fn columns(node: &Node) -> Vec<Track> {
    if node.style.grid_columns > 0 {
        vec![Track::Fr(1.0); usize::from(node.style.grid_columns)]
    } else if node.style.utility.grid_columns_none || node.tracks.is_empty() {
        vec![Track::Fr(1.0)]
    } else {
        node.tracks.clone()
    }
}

fn track_sizes(tracks: &[Track], available: f32, gap: f32) -> Vec<f32> {
    let (fixed, fractions) =
        tracks
            .iter()
            .fold((0.0, 0.0), |(fixed, fractions), track| match *track {
                Track::Pixels(size) => (fixed + size.max(0.0), fractions),
                Track::Fr(fraction) => (fixed, fractions + fraction.max(0.0)),
            });
    let free = (available - fixed - total_gaps(tracks.len(), gap)).max(0.0);
    let fraction_size = free / fractions.max(1.0);
    tracks
        .iter()
        .map(|track| match *track {
            Track::Pixels(length) => length.max(0.0),
            Track::Fr(weight) => weight.max(0.0) * fraction_size,
        })
        .collect()
}

fn total_gaps(count: usize, gap: f32) -> f32 {
    gap * count.saturating_sub(1) as f32
}

type Cell = (usize, usize, usize, usize);

fn axis(axis: GridAxis, tracks: usize) -> (Option<usize>, usize) {
    let line = |line| match line {
        GridLine::Line(value) if value > 0 => Some(value as usize - 1),
        GridLine::Line(value) => {
            Some((tracks + 1).saturating_sub(usize::from(value.unsigned_abs())))
        }
        _ => None,
    };
    let span = |line| match line {
        GridLine::Span(value) => usize::from(value).max(1),
        _ => 1,
    };
    match (line(axis.start), line(axis.end)) {
        (Some(start), Some(end)) => (Some(start.min(end)), start.abs_diff(end).max(1)),
        (Some(start), None) => (Some(start), span(axis.end)),
        (None, Some(end)) => {
            let count = span(axis.start);
            (Some(end.saturating_sub(count)), count)
        }
        (None, None) => (None, span(axis.end).max(span(axis.start))),
    }
}

fn placement(children: &Children<'_>, columns: usize, rows: usize) -> (usize, Vec<Cell>) {
    let typed = |child: &Node| {
        child.grid_cell.map(|[column, row, across, down]| {
            let column = usize::from(column).min(columns - 1);
            (
                column,
                usize::from(row),
                usize::from(across).clamp(1, columns - column),
                usize::from(down),
            )
        })
    };
    let axes: Vec<_> = children
        .iter()
        .map(|child| {
            if let Some((col, row, across, down)) = typed(child) {
                ((Some(col), across), (Some(row), down))
            } else {
                (
                    axis(child.style.utility.column, columns),
                    axis(child.style.utility.row, rows),
                )
            }
        })
        .collect();
    let has_utility = children.iter().any(|child| {
        child.style.utility.column != GridAxis::default()
            || child.style.utility.row != GridAxis::default()
    });
    if !has_utility {
        let cells = children
            .iter()
            .enumerate()
            .map(|(index, child)| typed(child).unwrap_or((index % columns, index / columns, 1, 1)))
            .collect();
        return (columns, cells);
    }
    let columns = axes.iter().fold(columns, |count, &((col, across), _)| {
        count.max(col.unwrap_or(0) + across)
    });
    let mut placed = vec![None; axes.len()];
    let mut occupied = Vec::new();
    let free = |(x, y, w, h): Cell, occupied: &[Cell]| {
        !occupied.iter().any(|&(col, row, width, height)| {
            x < col + width && col < x + w && y < row + height && row < y + h
        })
    };

    for (index, &((col, across), (row, down))) in axes.iter().enumerate() {
        if let (Some(col), Some(row)) = (col, row) {
            let cell = (col, row, across, down);
            placed[index] = Some(cell);
            occupied.push(cell);
        }
    }
    let mut columns = columns;
    for (index, &((col, across), (row, down))) in axes.iter().enumerate() {
        if let (None, Some(row)) = (col, row) {
            let col = (0..)
                .find(|&col| free((col, row, across, down), &occupied))
                .unwrap();
            let cell = (col, row, across, down);
            columns = columns.max(col + across);
            placed[index] = Some(cell);
            occupied.push(cell);
        }
    }
    let (mut cursor_col, mut cursor_row) = (0, 0);
    for (index, &((col, across), (_, down))) in axes.iter().enumerate() {
        if placed[index].is_some() {
            continue;
        }
        if let Some(col) = col {
            if col < cursor_col {
                cursor_row += 1;
            }
            cursor_col = col;
            while !free((cursor_col, cursor_row, across, down), &occupied) {
                cursor_row += 1;
            }
        } else {
            loop {
                if cursor_col + across > columns {
                    cursor_col = 0;
                    cursor_row += 1;
                }
                if free((cursor_col, cursor_row, across, down), &occupied) {
                    break;
                }
                cursor_col += 1;
            }
        }
        let cell = (cursor_col, cursor_row, across, down);
        placed[index] = Some(cell);
        occupied.push(cell);
    }
    (columns, placed.into_iter().flatten().collect())
}

fn row_tracks(node: &Node) -> Vec<Track> {
    if node.style.grid_rows > 0 {
        vec![Track::Fr(1.0); usize::from(node.style.grid_rows)]
    } else if node.style.utility.grid_rows_none {
        Vec::new()
    } else {
        node.row_tracks.clone()
    }
}

fn span_width(columns: &[f32], start: usize, count: usize, gap: f32) -> f32 {
    columns[start..start + count].iter().sum::<f32>() + total_gaps(count, gap)
}

fn track_positions(sizes: &[f32], bounds: f32, gap: f32, align: Distribution) -> Vec<f32> {
    let free = bounds - sizes.iter().sum::<f32>() - total_gaps(sizes.len(), gap);
    let (mut offset, extra) = distribute(align, free, sizes.len());
    sizes
        .iter()
        .map(|size| {
            let start = offset;
            offset += size + gap + extra;
            start
        })
        .collect()
}

fn rows(
    node: &Node,
    children: &Children<'_>,
    columns: &[f32],
    cells: &[Cell],
    explicit: Vec<Track>,
    height: Option<f32>,
    layout: &mut Measure<'_>,
) -> Vec<f32> {
    let requested = cells
        .iter()
        .map(|&(_, row, _, span)| row + span)
        .max()
        .unwrap_or(0);
    let gap = node.style.row_gap();
    let mut sizes = vec![0.0_f32; requested.max(explicit.len())];
    let mut spanning = Vec::new();
    for (child, &(column, row, across, down)) in children.iter().zip(cells) {
        let available = Size::new(
            span_width(columns, column, across, node.style.column_gap()),
            height.unwrap_or(UNBOUNDED),
        );
        let measured = layout.measure(child, available);
        if down == 1 {
            sizes[row] = sizes[row].max(measured.height);
        } else {
            spanning.push((row, down, measured.height));
        }
    }
    for (row, down, height) in spanning {
        let extra = (height - span_width(&sizes, row, down, gap)).max(0.0) / down as f32;
        for size in &mut sizes[row..row + down] {
            *size += extra;
        }
    }
    let (known_rows, auto_rows) = sizes.split_at_mut(explicit.len());
    if let Some(height) = height {
        let remaining = height - auto_rows.iter().sum::<f32>() - gap * auto_rows.len() as f32;
        known_rows.copy_from_slice(&track_sizes(&explicit, remaining, gap));
        if !auto_rows.is_empty()
            && matches!(
                node.style.align_content,
                Distribution::Stretch | Distribution::Normal
            )
        {
            let extra =
                (remaining - known_rows.iter().sum::<f32>() - total_gaps(known_rows.len(), gap)
                    + if known_rows.is_empty() { gap } else { 0.0 })
                .max(0.0)
                    / auto_rows.len() as f32;
            for size in auto_rows {
                *size += extra;
            }
        }
    } else {
        let fraction = known_rows
            .iter()
            .zip(&explicit)
            .filter_map(|(&size, &track)| match track {
                Track::Fr(weight) if weight > 0.0 => Some(size / weight),
                _ => None,
            })
            .fold(0.0, f32::max);
        for (size, track) in known_rows.iter_mut().zip(explicit) {
            *size = match track {
                Track::Pixels(length) => length.max(0.0),
                Track::Fr(weight) => fraction * weight.max(0.0),
            };
        }
    }
    sizes
}

pub(super) fn measure(
    node: &Node,
    children: &Children<'_>,
    available: Size,
    layout: &mut Measure<'_>,
) -> Size {
    let mut tracks = columns(node);
    let explicit = row_tracks(node);
    let (count, cells) = placement(children, tracks.len(), explicit.len());
    tracks.resize(count, Track::Fr(1.0));
    let columns = track_sizes(&tracks, available.width, node.style.column_gap());
    let rows = rows(node, children, &columns, &cells, explicit, None, layout);
    Size::new(
        available.width,
        rows.iter().sum::<f32>() + total_gaps(rows.len(), node.style.row_gap()),
    )
}

pub(super) fn flow(
    node: &Node,
    children: &Children<'_>,
    area: Rect,
    layout: &mut Measure<'_>,
) -> Vec<Rect> {
    let style = &node.style;
    let mut tracks = columns(node);
    let explicit = row_tracks(node);
    let (count, cells) = placement(children, tracks.len(), explicit.len());
    tracks.resize(count, Track::Fr(1.0));
    let columns = track_sizes(&tracks, area.width, style.column_gap());
    let rows = rows(
        node,
        children,
        &columns,
        &cells,
        explicit,
        Some(area.height),
        layout,
    );
    let x = track_positions(&columns, area.width, style.column_gap(), style.justify);
    let y = track_positions(&rows, area.height, style.row_gap(), style.align_content);
    let mut first = vec![0.0_f32; rows.len()];
    let mut last = vec![0.0_f32; rows.len()];
    let items = children
        .iter()
        .zip(cells.iter())
        .map(|(child, &(col, row, across, down))| {
            let size = Size::new(
                x[col + across - 1] + columns[col + across - 1] - x[col],
                y[row + down - 1] + rows[row + down - 1] - y[row],
            );
            let requested = layout.measure(child, size);
            let align = child.style.align_self.unwrap_or(style.align);
            let base = match align {
                Align::Baseline => {
                    let base = baseline(child, requested.height, false);
                    first[row] = first[row].max(base);
                    base
                }
                Align::BaselineLast => {
                    let from_bottom = requested.height - baseline(child, requested.height, true);
                    let end = row + down - 1;
                    last[end] = last[end].max(from_bottom);
                    from_bottom
                }
                _ => 0.0,
            };
            (child, size, requested, align, base)
        })
        .collect::<Vec<_>>();
    items
        .into_iter()
        .zip(cells)
        .map(
            |((child, size, requested, align, base), (col, row, _, down))| {
                let (left, width) = align_in(
                    child.style.justify_self.unwrap_or(style.justify_items),
                    child.style.width.is_some(),
                    requested.width,
                    size.width,
                );
                let (top, height) = align_in(
                    align,
                    child.style.height.is_some(),
                    requested.height,
                    size.height,
                );
                let top = match align {
                    Align::Baseline => first[row] - base,
                    Align::BaselineLast => size.height - height - last[row + down - 1] + base,
                    _ => top,
                };
                Rect::new(area.x + x[col] + left, area.y + y[row] + top, width, height)
            },
        )
        .collect()
}
