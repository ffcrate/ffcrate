use alloc::{collections::BTreeMap, format, string::ToString};

use ffcrate::{Graphic, Point, Rect, TextAnchor};

use super::*;
use crate::{
    Scale,
    geometry::{RangeAxis, fit_text, text},
    scales::{Extent, number},
};

impl Heatmap<'_> {
    pub(super) fn draw(&self, frame: &mut ChartFrame) {
        if self.columns.is_empty() || self.rows.is_empty() {
            return;
        }
        let left = (frame.size.width * 0.19).clamp(32.0, 112.0);
        let bounds = Rect::new(
            left,
            20.0,
            (frame.size.width - left - 12.0).max(1.0),
            (frame.size.height - 49.0).max(1.0),
        );
        frame.plot = bounds;
        let width = bounds.width / self.columns.len() as f32;
        let height = bounds.height / self.rows.len() as f32;
        let mut extent = Extent::default();
        for cell in self.cells {
            extent.add(cell.value, Scale::Linear);
        }
        let domain = self.domain.unwrap_or_else(|| extent.domain(Scale::Linear));
        let gradient = self.colors.unwrap_or([
            frame.colors.series[0].mix(frame.colors.background, 0.85),
            frame.colors.series[0],
        ]);
        for (index, cell) in self.cells.iter().enumerate() {
            let Some((&row, &column)) = self.rows.get(cell.row).zip(self.columns.get(cell.column))
            else {
                continue;
            };
            let Some(fraction) = Scale::Linear
                .unit(domain, cell.value)
                .map(|n| n.clamp(0.0, 1.0) as f32)
            else {
                continue;
            };
            let color = gradient[0].mix(gradient[1], fraction);
            let gap = width.min(height).min(3.0) * 0.5;
            let rect = Rect::new(
                bounds.x + width * cell.column as f32 + gap,
                bounds.y + height * cell.row as f32 + gap,
                width - 2.0 * gap.min(width / 3.0),
                height - 2.0 * gap.min(height / 3.0),
            )
            .intersection(bounds);
            let center = Point::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
            frame.push(Graphic::Rect {
                bounds: rect,
                radius: 2.0,
                fill: color,
            });
            if self.values && width > 36.0 && height > 18.0 {
                let luminance = (299 * u32::from(color.r)
                    + 587 * u32::from(color.g)
                    + 114 * u32::from(color.b))
                    / 1000;
                let ink = if luminance > 151 {
                    Color::BLACK
                } else {
                    Color::WHITE
                };
                frame.push(text(
                    center,
                    fit_text(&number(cell.value), width - 8.0, 11.0),
                    11.0,
                    ink,
                    TextAnchor::Middle,
                    true,
                ));
            }
            target(
                frame,
                MarkId::new(0, index as u64),
                row,
                column,
                number(cell.value),
                center,
                color,
                Region::Rect(rect),
            );
        }
        let horizontal_step = ((65.0 / width) as usize).max(1);
        for (index, name) in self.columns.iter().enumerate().step_by(horizontal_step) {
            let position = Point::new(bounds.x + width * (index as f32 + 0.5), 9.0);
            frame.labels(
                position,
                fit_text(name, width * horizontal_step as f32, 11.0),
                TextAnchor::Middle,
            );
        }
        let vertical_step = ((19.0 / height) as usize).max(1);
        for (index, name) in self.rows.iter().enumerate().step_by(vertical_step) {
            let position = Point::new(left - 6.0, bounds.y + height * (index as f32 + 0.5));
            frame.labels(position, fit_text(name, left - 8.0, 11.0), TextAnchor::End);
        }
        let y = bounds.y + bounds.height + 5.0;
        let step = bounds.width / 24.0;
        for index in 0..24 {
            frame.push(Graphic::Rect {
                bounds: Rect::new(left + step * index as f32, y, step + 0.05, 6.0),
                radius: 0.0,
                fill: gradient[0].mix(gradient[1], index as f32 / 23.0),
            });
        }
        frame.labels(
            Point::new(left, y + 16.0),
            number(domain.min()),
            TextAnchor::Start,
        );
        frame.labels(
            Point::new(left + bounds.width, y + 16.0),
            number(domain.max()),
            TextAnchor::End,
        );
    }

    pub(super) fn rows(&self, output: &mut Vec<DataRow>) {
        for cell in self.cells {
            if let Some((&r, &c)) = self.rows.get(cell.row).zip(self.columns.get(cell.column)) {
                output.push(DataRow::new(r, c, cell.value.to_string(), ""));
            }
        }
    }
}

impl Timeline<'_> {
    fn valid(&self, interval: &Interval<'_>) -> bool {
        interval.lane < self.lanes.len()
            && interval.start <= interval.end
            && self.axis.scale.accepts(interval.start)
            && self.axis.scale.accepts(interval.end)
    }

    pub(super) fn draw(&self, frame: &mut ChartFrame, state: &ChartState) {
        if self.lanes.is_empty() {
            return;
        }
        let left = (frame.size.width * 0.23).clamp(40.0, 145.0);
        let plot = Rect::new(
            left,
            11.0,
            (frame.size.width - left - 14.0).max(1.0),
            (frame.size.height - 38.0).max(1.0),
        );
        frame.plot = plot;
        let mut extent = Extent::default();
        let mut palettes = BTreeMap::new();
        let mut tracks = alloc::vec![1; self.lanes.len()];
        for interval in self.intervals.iter().filter(|value| self.valid(value)) {
            extent.add(interval.start, self.axis.scale);
            extent.add(interval.end, self.axis.scale);
            let count = palettes.len();
            let color = *palettes
                .entry(interval.series)
                .or_insert(frame.colors.series(count));
            frame.legend_entry(
                interval.series,
                interval.category,
                interval.color.unwrap_or(color),
            );
            tracks[interval.lane] = tracks[interval.lane].max(u16::from(interval.track) + 1);
        }
        let full = self
            .axis
            .domain
            .filter(|d| self.axis.scale.accepts(d.min()))
            .unwrap_or_else(|| extent.domain(self.axis.scale));
        let domain = state
            .zoom()
            .and_then(|zoom| zoom.intersection(full))
            .unwrap_or(full);
        frame.range = Some(RangeAxis {
            domain,
            scale: self.axis.scale,
            horizontal: false,
        });
        let x = |value| {
            self.axis
                .scale
                .unit(domain, value)
                .map(|f| plot.x + f.clamp(0.0, 1.0) as f32 * plot.width)
        };
        let height = plot.height / self.lanes.len() as f32;
        for (lane, label) in self.lanes.iter().enumerate() {
            let y = plot.y + height * lane as f32;
            if lane % 2 == 0 {
                frame.push(Graphic::Rect {
                    bounds: Rect::new(plot.x, y, plot.width, height),
                    radius: 0.0,
                    fill: frame.colors.grid.with_alpha(70),
                });
            }
            frame.labels(
                Point::new(left - 6.0, y + height / 2.0),
                fit_text(label, left - 8.0, 11.0),
                TextAnchor::End,
            );
        }
        let ticks = (plot.width / 100.0).max(2.0) as usize;
        for tick in self.axis.ticks_for(domain, ticks) {
            if let Some(x) = x(tick) {
                frame.line(
                    Point::new(x, plot.y),
                    Point::new(x, plot.y + plot.height),
                    frame.colors.grid,
                    1.0,
                );
                let width = plot.width / ticks as f32;
                let x = x.clamp(width / 2.0, frame.size.width - width / 2.0);
                frame.labels(
                    Point::new(x, plot.y + plot.height + 12.0),
                    fit_text(&self.axis.format.format(tick), width, 11.0),
                    TextAnchor::Middle,
                );
            }
        }
        for interval in self
            .intervals
            .iter()
            .filter(|interval| self.valid(interval) && state.is_visible(interval.series))
        {
            if interval.end < domain.min() || interval.start > domain.max() {
                continue;
            }
            let (Some(start), Some(end)) = (x(interval.start), x(interval.end)) else {
                continue;
            };
            let height = height / f32::from(tracks[interval.lane]);
            let lane_height = plot.height / self.lanes.len() as f32;
            let y =
                plot.y + interval.lane as f32 * lane_height + f32::from(interval.track) * height;
            let padding = (height * 0.12).min(3.0);
            let bounds = Rect::new(
                start,
                y + padding,
                (end - start).max(1.0),
                (height - padding * 2.0).max(1.0),
            )
            .intersection(plot);
            let color = interval.color.unwrap_or(palettes[&interval.series]);
            frame.push(Graphic::Rect {
                bounds,
                radius: 4.0,
                fill: color,
            });
            let position = Point::new(
                bounds.x + bounds.width / 2.0,
                bounds.y + bounds.height / 2.0,
            );
            if bounds.width > 38.0 && bounds.height > 14.0 {
                let light = (299 * u32::from(color.r)
                    + 587 * u32::from(color.g)
                    + 114 * u32::from(color.b))
                    / 1000
                    > 151;
                frame.push(text(
                    position,
                    fit_text(interval.label, bounds.width - 8.0, 11.0),
                    11.0,
                    if light { Color::BLACK } else { Color::WHITE },
                    TextAnchor::Middle,
                    true,
                ));
            }
            target(
                frame,
                MarkId::new(interval.series, interval.id),
                self.lanes[interval.lane],
                interval.label,
                format!(
                    "{} – {}",
                    self.axis.format.format(interval.start),
                    self.axis.format.format(interval.end)
                ),
                position,
                color,
                Region::Rect(bounds),
            );
        }
    }

    pub(super) fn rows(&self, output: &mut Vec<DataRow>) {
        for entry in self.intervals.iter().filter(|value| self.valid(value)) {
            output.push(DataRow::new(
                self.lanes[entry.lane],
                entry.label,
                format!(
                    "{} – {}",
                    self.axis.format.format(entry.start),
                    self.axis.format.format(entry.end)
                ),
                format!("{} · track {}", entry.category, u16::from(entry.track) + 1),
            ));
        }
    }
}

impl Bullet<'_> {
    pub(super) fn draw(&self, frame: &mut ChartFrame) {
        let plot = Rect::new(
            18.0,
            frame.size.height * 0.27,
            frame.size.width - 36.0,
            frame.size.height * 0.27,
        );
        frame.plot = plot;
        let x = |value| {
            self.axis
                .scale
                .unit(self.domain, value)
                .map(|f| plot.x + f.clamp(0.0, 1.0) as f32 * plot.width)
        };
        frame.push(Graphic::Rect {
            bounds: plot,
            radius: 4.0,
            fill: frame.colors.grid,
        });
        let mut start = plot.x;
        for band in self.bands {
            if let Some(end) = x(band.end).filter(|&end| end > start) {
                frame.push(Graphic::Rect {
                    bounds: Rect::new(start, plot.y, end - start, plot.height),
                    radius: 0.0,
                    fill: band.color,
                });
                start = end;
            }
        }
        if let Some(end) = x(self.value) {
            let bounds = Rect::new(
                plot.x,
                plot.y + plot.height * 0.28,
                (end - plot.x).max(1.0),
                plot.height * 0.44,
            );
            let ink = frame.colors.series[0];
            frame.push(Graphic::Rect {
                bounds,
                radius: 2.0,
                fill: ink,
            });
            target(
                frame,
                MarkId::new(0, 0),
                "KPI",
                "Actual",
                self.axis.format.format(self.value),
                Point::new(end, plot.y + plot.height / 2.0),
                ink,
                Region::Rect(bounds),
            );
        }
        if let Some(target_x) = x(self.target) {
            let ink = frame.colors.foreground;
            let bounds = Rect::new(target_x - 4.0, plot.y, 8.0, plot.height);
            frame.line(
                Point::new(target_x, plot.y + 2.0),
                Point::new(target_x, plot.y + plot.height - 2.0),
                ink,
                3.0,
            );
            target(
                frame,
                MarkId::new(0, 1),
                "KPI",
                "Target",
                self.axis.format.format(self.target),
                Point::new(target_x, plot.y + plot.height / 2.0),
                ink,
                Region::Rect(bounds),
            );
        }
        for tick in self
            .axis
            .ticks_for(self.domain, (plot.width / 65.0) as usize)
        {
            if let Some(at) = x(tick) {
                frame.labels(
                    Point::new(at, plot.y + plot.height + 12.0),
                    self.axis.format.format(tick),
                    TextAnchor::Middle,
                );
            }
        }
    }
    pub(super) fn rows(&self, output: &mut Vec<DataRow>) {
        for (name, value) in [("Actual", self.value), ("Target", self.target)] {
            output.push(DataRow::new("KPI", name, value.to_string(), ""));
        }
    }
}
