use alloc::{collections::BTreeMap, format, string::ToString, vec::Vec};

use ffcrate::{Color, Graphic, Point, Rect, Stroke, TextAnchor};

use crate::{
    Axis, AxisFormat, ChartFrame, ChartState, DataRow, Domain, Mark, MarkId, Scale,
    geometry::{RangeAxis, Region, dot, fit_text, rect},
    scales::{Extent, number},
};

/// A point in data coordinates. A missing value breaks continuous series.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub x: f64,
    pub y: Option<f64>,
    pub weight: f64,
    pub key: Option<u64>,
}

impl Sample {
    pub const fn new(x: f64, y: f64) -> Self {
        Self {
            x,
            y: Some(y),
            weight: 1.0,
            key: None,
        }
    }
    pub const fn gap(x: f64) -> Self {
        Self {
            x,
            y: None,
            weight: 1.0,
            key: None,
        }
    }
    pub const fn weight(mut self, value: f64) -> Self {
        self.weight = value;
        self
    }
    pub const fn key(mut self, value: u64) -> Self {
        self.key = Some(value);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RangeSample {
    pub x: f64,
    pub low: f64,
    pub high: f64,
}

impl RangeSample {
    pub const fn new(x: f64, low: f64, high: f64) -> Self {
        Self { x, low, high }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candle {
    pub x: f64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
}

impl Candle {
    pub const fn new(x: f64, open: f64, high: f64, low: f64, close: f64) -> Self {
        Self {
            x,
            open,
            high,
            low,
            close,
        }
    }

    fn valid(self) -> bool {
        self.low <= self.open.min(self.close) && self.high >= self.open.max(self.close)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxSample {
    pub x: f64,
    pub low: f64,
    pub q1: f64,
    pub median: f64,
    pub q3: f64,
    pub high: f64,
}

impl BoxSample {
    pub const fn new(x: f64, low: f64, q1: f64, median: f64, q3: f64, high: f64) -> Self {
        Self {
            x,
            low,
            q1,
            median,
            q3,
            high,
        }
    }

    fn valid(self) -> bool {
        self.low <= self.q1
            && self.q1 <= self.median
            && self.median <= self.q3
            && self.q3 <= self.high
    }
}

/// A precomputed profile. The first value in each pair is the value on Y and
/// the second is its nonnegative density. Profiles render symmetrically about X.
#[derive(Clone, Copy)]
pub struct ViolinSample<'a> {
    pub x: f64,
    pub density: &'a [(f64, f64)],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WaterfallValue {
    Change(f64),
    Total,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterfallStep {
    pub x: f64,
    pub value: WaterfallValue,
}

impl WaterfallStep {
    pub const fn change(x: f64, value: f64) -> Self {
        Self {
            x,
            value: WaterfallValue::Change(value),
        }
    }
    pub const fn total(x: f64) -> Self {
        Self {
            x,
            value: WaterfallValue::Total,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineStyle {
    #[default]
    Linear,
    StepBefore,
    StepAfter,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum BarMode {
    #[default]
    Grouped,
    Stacked,
    Percent,
}

#[derive(Clone, Copy)]
pub enum SeriesData<'a> {
    Line(&'a [Sample], LineStyle),
    /// Grouped draws from zero. Stacked and Percent share the stack with other area series.
    Area(&'a [Sample], BarMode),
    Bars(&'a [Sample], BarMode),
    Scatter(&'a [Sample]),
    Bubble(&'a [Sample]),
    Lollipop(&'a [Sample]),
    Band(&'a [RangeSample]),
    Errors(&'a [RangeSample]),
    Waterfall(&'a [WaterfallStep]),
    Candlestick(&'a [Candle]),
    Ohlc(&'a [Candle]),
    BoxPlot(&'a [BoxSample]),
    Violin(&'a [ViolinSample<'a>]),
    Rule(f64),
}

#[derive(Clone, Copy)]
pub struct Series<'a> {
    pub id: u64,
    pub name: &'a str,
    pub data: SeriesData<'a>,
    pub color: Option<Color>,
    pub secondary: bool,
    pub line_width: f32,
}

impl<'a> Series<'a> {
    pub const fn new(id: u64, name: &'a str, data: SeriesData<'a>) -> Self {
        Self {
            id,
            name,
            data,
            color: None,
            secondary: false,
            line_width: 2.2,
        }
    }
    pub const fn color(mut self, value: Color) -> Self {
        self.color = Some(value);
        self
    }
    pub const fn secondary(mut self, use_axis: bool) -> Self {
        self.secondary = use_axis;
        self
    }
    pub fn line_width(mut self, value: f32) -> Self {
        if value.is_finite() {
            self.line_width = value.clamp(0.5, 20.0);
        }
        self
    }
}

#[derive(Clone)]
pub struct Cartesian<'a> {
    pub series: &'a [Series<'a>],
    pub x: Axis<'a>,
    pub y: Axis<'a>,
    pub secondary_y: Axis<'a>,
    pub horizontal: bool,
    pub axes: bool,
}

impl<'a> Cartesian<'a> {
    pub fn new(series: &'a [Series<'a>]) -> Self {
        Self {
            series,
            x: Axis::default(),
            y: Axis::default(),
            secondary_y: Axis::default(),
            horizontal: false,
            axes: true,
        }
    }
    pub fn x(mut self, axis: Axis<'a>) -> Self {
        self.x = axis;
        self
    }
    pub fn y(mut self, axis: Axis<'a>) -> Self {
        self.y = axis;
        self
    }
    pub fn secondary_y(mut self, axis: Axis<'a>) -> Self {
        self.secondary_y = axis;
        self
    }
    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }
    pub fn axes(mut self, axes: bool) -> Self {
        self.axes = axes;
        self
    }
}

#[derive(Clone, Copy, Default)]
struct Span {
    low: f64,
    high: f64,
}

impl Span {
    fn new(low: f64, high: f64) -> Self {
        Self { low, high }
    }
}

fn number_key(value: f64) -> u64 {
    if value == 0.0 { 0 } else { value.to_bits() }
}

type StackKey = (bool, bool, BarMode, u64);

fn stack_key(series: Series<'_>, x: f64) -> Option<StackKey> {
    let (area, mode) = match series.data {
        SeriesData::Bars(_, mode) => (false, mode),
        SeriesData::Area(_, mode) => (true, mode),
        _ => return None,
    };
    (mode != BarMode::Grouped).then_some((area, series.secondary, mode, number_key(x)))
}

fn stacked_values(series: &[Series<'_>], state: &ChartState) -> Vec<Vec<Option<Span>>> {
    let mut totals: BTreeMap<StackKey, Span> = BTreeMap::new();
    for &series in series {
        if !state.is_visible(series.id) {
            continue;
        }
        if let SeriesData::Area(points, BarMode::Percent)
        | SeriesData::Bars(points, BarMode::Percent) = series.data
        {
            for point in points {
                if let Some(y) = point.y.filter(|v| v.is_finite()) {
                    let span = totals
                        .entry(stack_key(series, point.x).unwrap())
                        .or_default();
                    if y < 0.0 {
                        span.low += y;
                    } else {
                        span.high += y;
                    }
                }
            }
        }
    }
    let mut offsets: BTreeMap<StackKey, Span> = BTreeMap::new();
    series
        .iter()
        .map(|&series| {
            if !state.is_visible(series.id) {
                return Vec::new();
            }
            let points = match series.data {
                SeriesData::Area(points, _) | SeriesData::Bars(points, _) => points,
                SeriesData::Waterfall(steps) => return waterfall(steps).collect(),
                _ => return Vec::new(),
            };
            points
                .iter()
                .map(|point| {
                    let y = point.y.filter(|value| value.is_finite())?;
                    let Some(key) = stack_key(series, point.x) else {
                        return Some(Span::new(0.0, y));
                    };
                    let offset = offsets.entry(key).or_default();
                    let y = totals.get(&key).map_or(y, |total| {
                        let divisor = if y < 0.0 { total.low.abs() } else { total.high };
                        if divisor > 0.0 { y / divisor } else { 0.0 }
                    });
                    let before = if y < 0.0 {
                        &mut offset.low
                    } else {
                        &mut offset.high
                    };
                    let span = Span::new(*before, *before + y);
                    *before = span.high;
                    Some(span)
                })
                .collect()
        })
        .collect()
}

fn waterfall(steps: &[WaterfallStep]) -> impl Iterator<Item = Option<Span>> + '_ {
    let mut total = 0.0;
    steps.iter().map(move |step| match step.value {
        WaterfallValue::Total => Some(Span::new(0.0, total)),
        WaterfallValue::Change(delta) if delta.is_finite() && (total + delta).is_finite() => {
            let previous = total;
            total += delta;
            Some(Span::new(previous, total))
        }
        _ => None,
    })
}

#[derive(Clone, Copy)]
struct Coordinates {
    plot: Rect,
    x: Domain,
    y: [Domain; 2],
    scales: [Scale; 3],
    horizontal: bool,
}

impl Coordinates {
    fn point(self, x: f64, y: f64, secondary: bool) -> Option<Point> {
        let index = usize::from(secondary);
        let fraction = |ratio: Option<f64>| ratio.map(|n| n.clamp(-1e6, 1e6) as f32);
        let x = fraction(self.scales[0].unit(self.x, x))?;
        let y = fraction(self.scales[index + 1].unit(self.y[index], y))?;
        Some(self.unit(x, y))
    }

    fn unit(self, x: f32, y: f32) -> Point {
        let plot = self.plot;
        if self.horizontal {
            Point::new(plot.x + plot.width * y, plot.y + plot.height * x)
        } else {
            Point::new(plot.x + plot.width * x, plot.y + plot.height * (1.0 - y))
        }
    }

    fn category_offset(self, mut point: Point, offset: f32) -> Point {
        if self.horizontal {
            point.y += offset;
        } else {
            point.x += offset;
        }
        point
    }

    fn within(self, point: Point) -> bool {
        point.x >= self.plot.x
            && point.y >= self.plot.y
            && point.x <= self.plot.x + self.plot.width
            && point.y <= self.plot.y + self.plot.height
    }

    fn baseline(self, secondary: bool, value: f64) -> f64 {
        if self.scales[usize::from(secondary) + 1] == Scale::Log && value <= 0.0 {
            self.y[usize::from(secondary)].min()
        } else {
            value
        }
    }
}

impl Cartesian<'_> {
    pub(crate) fn draw(&self, frame: &mut ChartFrame, state: &ChartState, budget: usize) {
        let values = stacked_values(self.series, state);
        let coordinates = self.coordinates(frame, state, &values);
        frame.plot = coordinates.plot;
        frame.range = Some(RangeAxis {
            domain: coordinates.x,
            scale: self.x.scale,
            horizontal: self.horizontal,
        });
        self.draw_axes(frame, coordinates);
        let budget = if budget > 0 {
            budget.max(4)
        } else {
            (coordinates.plot.width as usize * 2).clamp(128, 4096)
        };
        let groups = self
            .series
            .iter()
            .filter(|series| {
                state.is_visible(series.id)
                    && matches!(series.data, SeriesData::Bars(_, BarMode::Grouped))
            })
            .count()
            .max(1);
        let slot = self.category_slot(coordinates, state);
        let mut group = 0;
        let secondary = [self.y.format, self.secondary_y.format];
        for (index, &series) in self.series.iter().enumerate() {
            let color = series.color.unwrap_or_else(|| frame.colors.series(index));
            frame.legend_entry(series.id, series.name, color);
            if !state.is_visible(series.id) {
                continue;
            }
            let mut painter = SeriesPainter {
                frame,
                coordinates,
                series,
                color,
                x_format: self.x.format,
                y_format: secondary[usize::from(series.secondary)],
                slot,
            };
            let spans = &values[index];
            match series.data {
                SeriesData::Line(points, style) => painter.continuous(points, &[], style, budget),
                SeriesData::Area(points, _) => {
                    painter.continuous(points, spans, LineStyle::Linear, budget)
                }
                SeriesData::Scatter(points)
                | SeriesData::Bubble(points)
                | SeriesData::Lollipop(points) => painter.scatter(points),
                SeriesData::Bars(points, mode) => {
                    let (width, shift) = if mode == BarMode::Grouped {
                        let width = slot * 0.8 / groups as f32;
                        let shift = (group as f32 + 0.5) * width - slot * 0.4;
                        group += 1;
                        (width * 0.92, shift)
                    } else {
                        (slot * 0.8, 0.)
                    };
                    for (index, (sample, span)) in points.iter().zip(spans).enumerate() {
                        if let (Some(y), Some(span)) = (sample.y, span) {
                            painter.bar(
                                sample.x,
                                *span,
                                width,
                                shift,
                                sample.key.unwrap_or(index as u64),
                                y,
                                color,
                            );
                        }
                    }
                }
                SeriesData::Band(points) | SeriesData::Errors(points) => painter.range(points),
                SeriesData::Waterfall(steps) => painter.waterfall(steps, spans),
                SeriesData::Candlestick(points) | SeriesData::Ohlc(points) => {
                    painter.candles(points)
                }
                SeriesData::BoxPlot(points) => painter.boxes(points),
                SeriesData::Violin(profiles) => painter.violins(profiles),
                SeriesData::Rule(value) => {
                    if let Some(a) = painter.point(coordinates.x.min(), value)
                        && let Some(b) = painter.point(coordinates.x.max(), value)
                        && let Some((a, b)) = clip_line(frame.plot, a, b)
                    {
                        frame.line(a, b, color, series.line_width);
                    }
                }
            }
        }
    }

    fn coordinates(
        &self,
        frame: &ChartFrame,
        state: &ChartState,
        spans: &[Vec<Option<Span>>],
    ) -> Coordinates {
        let mut x = Extent::default();
        let mut y = [Extent::default(); 2];
        let mut first = f64::INFINITY;
        let mut second = f64::INFINITY;
        let mut last = f64::NEG_INFINITY;
        let mut penultimate = f64::NEG_INFINITY;
        let mut bars = false;
        let y_scales = [self.y.scale, self.secondary_y.scale];
        for (index, series) in self
            .series
            .iter()
            .enumerate()
            .filter(|(_, series)| state.is_visible(series.id))
        {
            let axis = usize::from(series.secondary);
            let mut include = |px: f64, low: f64, high: f64| {
                x.add(px, self.x.scale);
                y[axis].add(low, y_scales[axis]);
                y[axis].add(high, y_scales[axis]);
                if self.x.scale.accepts(px) {
                    if px < first {
                        second = first;
                        first = px;
                    } else if px > first {
                        second = second.min(px);
                    }
                    if px > last {
                        penultimate = last;
                        last = px;
                    } else if px < last {
                        penultimate = penultimate.max(px);
                    }
                }
            };
            match series.data {
                SeriesData::Line(points, _)
                | SeriesData::Scatter(points)
                | SeriesData::Bubble(points)
                | SeriesData::Lollipop(points) => {
                    let zero = matches!(series.data, SeriesData::Lollipop(_));
                    for sample in points {
                        if let Some(value) = sample.y {
                            include(sample.x, if zero { 0.0 } else { value }, value);
                        }
                    }
                }
                SeriesData::Area(points, _) | SeriesData::Bars(points, _) => {
                    bars |= matches!(series.data, SeriesData::Bars(_, _));
                    for (sample, span) in points.iter().zip(&spans[index]) {
                        if let Some(span) = span {
                            include(sample.x, span.low, span.high);
                        }
                    }
                }
                SeriesData::Band(points) | SeriesData::Errors(points) => {
                    for sample in points {
                        include(sample.x, sample.low, sample.high);
                    }
                }
                SeriesData::Waterfall(steps) => {
                    bars = true;
                    for (step, span) in steps.iter().zip(&spans[index]) {
                        if let Some(span) = span {
                            include(step.x, span.low, span.high);
                        }
                    }
                }
                SeriesData::Candlestick(points) | SeriesData::Ohlc(points) => {
                    bars = true;
                    for sample in points.iter().filter(|sample| sample.valid()) {
                        include(sample.x, sample.low, sample.high);
                    }
                }
                SeriesData::BoxPlot(points) => {
                    bars = true;
                    for sample in points.iter().filter(|sample| sample.valid()) {
                        include(sample.x, sample.low, sample.high);
                    }
                }
                SeriesData::Violin(profiles) => {
                    bars = true;
                    for sample in profiles {
                        for &(value, _) in sample.density {
                            include(sample.x, value, value);
                        }
                    }
                }
                SeriesData::Rule(value) => y[axis].add(value, y_scales[axis]),
            }
        }
        let extent = x.domain(self.x.scale);
        let edge_domain = if bars
            && self.x.scale == Scale::Linear
            && second.is_finite()
            && penultimate.is_finite()
        {
            Domain::new(
                first - (second - first) * 0.5,
                last + (last - penultimate) * 0.5,
            )
            .unwrap_or(extent)
        } else {
            extent
        };
        let choose = |axis: Axis<'_>, fitting: Domain| {
            axis.domain
                .filter(|domain| axis.scale.accepts(domain.min()))
                .unwrap_or(fitting)
        };
        let x_domain = choose(self.x, edge_domain);
        let domain = state
            .zoom()
            .and_then(|zoom| zoom.intersection(x_domain))
            .unwrap_or(x_domain);
        let second_axis = self.series.iter().any(|series| series.secondary);
        let small = frame.size.width < 260.0;
        let (left, right, top, bottom) = if !self.axes {
            (4., 4., 5., 5.)
        } else if self.horizontal {
            (
                if small { 50. } else { 100. },
                15.,
                if second_axis { 32. } else { 10. },
                28.,
            )
        } else {
            (
                if small { 38. } else { 55. },
                if second_axis { 50. } else { 17. },
                12.,
                if self.x.title.is_empty() { 24. } else { 41. },
            )
        };
        Coordinates {
            plot: Rect::new(
                left,
                top,
                (frame.size.width - left - right).max(1.),
                (frame.size.height - top - bottom).max(1.),
            ),
            x: domain,
            y: [
                choose(self.y, y[0].domain(self.y.scale)),
                choose(self.secondary_y, y[1].domain(self.secondary_y.scale)),
            ],
            scales: [self.x.scale, self.y.scale, self.secondary_y.scale],
            horizontal: self.horizontal,
        }
    }

    fn draw_axes(&self, frame: &mut ChartFrame, c: Coordinates) {
        if !self.axes {
            return;
        }
        let r = c.plot;
        let grid = frame.colors.grid;
        let ink = frame.colors.axis;
        let secondary = self.series.iter().any(|series| series.secondary);
        let x_count = if self.horizontal {
            (r.height / 25.) as usize
        } else {
            (r.width / 78.) as usize
        };
        let left = r.x;
        for tick in self.x.ticks_for(c.x, x_count) {
            let Some(t) = self.x.scale.unit(c.x, tick) else {
                continue;
            };
            let a = c.unit(t as f32, 0.0);
            let b = c.unit(t as f32, 1.0);
            if !matches!(self.x.format, AxisFormat::Categories(_)) {
                frame.line(a, b, grid, 1.0);
            }
            let label = self.x.format.format(tick);
            if self.horizontal {
                frame.labels(
                    Point::new(left - 6.0, a.y),
                    fit_text(&label, left - 8.0, 11.0),
                    TextAnchor::End,
                );
            } else {
                let width = r.width / x_count.max(2) as f32;
                let position = Point::new(
                    a.x.clamp(width / 2., frame.size.width - width / 2.),
                    a.y + 13.,
                );
                frame.labels(
                    position,
                    fit_text(&label, width + 2.0, 11.0),
                    TextAnchor::Middle,
                );
            }
        }
        let y_count = if c.horizontal {
            (r.width / 52.) as usize
        } else {
            (r.height / 27.) as usize
        };
        for (index, axis) in [self.y, self.secondary_y]
            .into_iter()
            .enumerate()
            .take(1 + usize::from(secondary))
        {
            for tick in axis.ticks_for(c.y[index], y_count) {
                let Some(t) = axis.scale.unit(c.y[index], tick) else {
                    continue;
                };
                let a = c.unit(0.0, t as f32);
                let b = c.unit(1.0, t as f32);
                if index == 0 {
                    frame.line(a, b, grid, 1.0);
                }
                let label = axis.format.format(tick);
                if c.horizontal {
                    frame.labels(
                        Point::new(a.x, if index == 0 { b.y + 12.0 } else { a.y - 9.0 }),
                        label,
                        TextAnchor::Middle,
                    );
                } else if index == 0 {
                    frame.labels(
                        Point::new(a.x - 6., a.y),
                        fit_text(&label, left - 8., 11.),
                        TextAnchor::End,
                    );
                } else {
                    frame.labels(
                        Point::new(b.x + 4., b.y),
                        fit_text(&label, frame.size.width - b.x - 5., 11.),
                        TextAnchor::Start,
                    );
                }
            }
        }
        frame.line(
            Point::new(r.x, r.y + r.height),
            Point::new(r.x + r.width, r.y + r.height),
            ink.with_alpha(130),
            1.0,
        );
        if !c.horizontal && !self.x.title.is_empty() {
            frame.labels(
                Point::new(r.x + r.width / 2., frame.size.height - 9.),
                self.x.title,
                TextAnchor::Middle,
            );
        }
    }

    fn category_slot(&self, c: Coordinates, state: &ChartState) -> f32 {
        let mut positions = Vec::new();
        let mut add = |x: f64| {
            if let Some(value) = self.x.scale.unit(c.x, x)
                && (-0.5..=1.5).contains(&value)
            {
                positions.push(value);
            }
        };
        for series in self
            .series
            .iter()
            .filter(|series| state.is_visible(series.id))
        {
            match series.data {
                SeriesData::Bars(rows, _) | SeriesData::Lollipop(rows) => {
                    rows.iter().for_each(|row| add(row.x))
                }
                SeriesData::Waterfall(rows) => rows.iter().for_each(|row| add(row.x)),
                SeriesData::Candlestick(rows) | SeriesData::Ohlc(rows) => {
                    rows.iter().for_each(|row| add(row.x))
                }
                SeriesData::BoxPlot(rows) => rows.iter().for_each(|row| add(row.x)),
                SeriesData::Violin(rows) => rows.iter().for_each(|row| add(row.x)),
                SeriesData::Errors(rows) => rows.iter().for_each(|row| add(row.x)),
                _ => {}
            }
        }
        positions.sort_unstable_by(f64::total_cmp);
        let span = positions
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .filter(|gap| *gap > 1e-9)
            .fold(1.0_f64, f64::min);
        let size = if c.horizontal {
            c.plot.height
        } else {
            c.plot.width
        };
        ((span as f32) * size).clamp(1.0, (size * 0.75).max(1.0))
    }

    pub(crate) fn rows(&self, output: &mut Vec<DataRow>) {
        for series in self.series {
            let x = |v| self.x.format.format(v);
            let row = |label, value, details| DataRow::new(series.name, label, value, details);
            match series.data {
                SeriesData::Line(points, _)
                | SeriesData::Area(points, _)
                | SeriesData::Bars(points, _)
                | SeriesData::Scatter(points)
                | SeriesData::Bubble(points)
                | SeriesData::Lollipop(points) => {
                    for sample in points {
                        output.push(row(
                            x(sample.x),
                            sample.y.map(|n| n.to_string()).unwrap_or_default(),
                            if matches!(series.data, SeriesData::Bubble(_)) {
                                format!("Size {}", sample.weight)
                            } else {
                                Default::default()
                            },
                        ));
                    }
                }
                SeriesData::Band(points) | SeriesData::Errors(points) => {
                    for sample in points {
                        output.push(row(
                            x(sample.x),
                            format!("{} – {}", sample.low, sample.high),
                            format!("Low {}, high {}", sample.low, sample.high),
                        ));
                    }
                }
                SeriesData::Waterfall(steps) => {
                    for (step, span) in steps.iter().zip(waterfall(steps)) {
                        if let Some(span) = span {
                            output.push(row(
                                x(step.x),
                                span.high.to_string(),
                                format!("Previous {}", span.low),
                            ));
                        }
                    }
                }
                SeriesData::Candlestick(points) | SeriesData::Ohlc(points) => {
                    for c in points {
                        output.push(row(
                            x(c.x),
                            c.close.to_string(),
                            format!("Open {}, high {}, low {}", c.open, c.high, c.low),
                        ));
                    }
                }
                SeriesData::BoxPlot(points) => {
                    for p in points {
                        output.push(row(
                            x(p.x),
                            p.median.to_string(),
                            format!("Low {}, Q1 {}, Q3 {}, high {}", p.low, p.q1, p.q3, p.high),
                        ));
                    }
                }
                SeriesData::Violin(profiles) => {
                    for profile in profiles {
                        for &(value, density) in profile.density {
                            output.push(row(
                                x(profile.x),
                                value.to_string(),
                                format!("Density {density}"),
                            ));
                        }
                    }
                }
                SeriesData::Rule(value) => output.push(row(
                    "Reference".into(),
                    value.to_string(),
                    Default::default(),
                )),
            }
        }
    }
}

struct SeriesPainter<'a, 'data> {
    frame: &'a mut ChartFrame,
    coordinates: Coordinates,
    series: Series<'data>,
    color: Color,
    x_format: AxisFormat<'data>,
    y_format: AxisFormat<'data>,
    slot: f32,
}

impl SeriesPainter<'_, '_> {
    fn point(&self, x: f64, y: f64) -> Option<Point> {
        self.coordinates.point(x, y, self.series.secondary)
    }

    fn mark(
        &mut self,
        item: u64,
        x: f64,
        value: impl Into<alloc::string::String>,
        position: Point,
        region: Region,
        snap: bool,
    ) {
        self.frame.target(
            Mark {
                id: MarkId::new(self.series.id, item),
                series: self.series.name.into(),
                label: self.x_format.format(x),
                value: value.into(),
                color: self.color,
                position,
            },
            region,
            snap,
        );
    }

    fn stroke(&self) -> Stroke {
        Stroke::new(self.color, self.series.line_width)
    }

    fn run(&mut self, points: &[Point]) {
        let mut clipped = Vec::new();
        for ends in points.windows(2) {
            let segment = clip_line(self.frame.plot, ends[0], ends[1]);
            if let Some((from, to)) = segment {
                if clipped.last().is_some_and(|&last| last != from) {
                    self.frame
                        .push(Graphic::line(clipped.drain(..), self.stroke()));
                }
                if clipped.is_empty() {
                    clipped.push(from);
                }
                clipped.push(to);
            } else if clipped.len() > 1 {
                self.frame
                    .push(Graphic::line(clipped.drain(..), self.stroke()));
            }
        }
        if clipped.len() > 1 {
            self.frame.push(Graphic::line(clipped, self.stroke()));
        }
    }

    fn polygon(&mut self, points: Vec<Point>, fill: Color, outline: Option<Stroke>) -> Vec<Point> {
        let points = clip_polygon(self.frame.plot, points);
        if points.len() >= 3 {
            self.frame
                .push(Graphic::polygon(points.iter().copied(), fill, outline));
        }
        points
    }

    fn continuous(
        &mut self,
        points: &[Sample],
        spans: &[Option<Span>],
        style: LineStyle,
        budget: usize,
    ) {
        let c = self.coordinates;
        let sorted = points.is_sorted_by(|a, b| a.x.total_cmp(&b.x).is_le());
        let offset = if sorted {
            points
                .partition_point(|p| p.x < c.x.min())
                .saturating_sub(1)
        } else {
            0
        };
        let stop = if sorted {
            points
                .partition_point(|p| p.x <= c.x.max())
                .saturating_add(1)
                .min(points.len())
        } else {
            points.len()
        };
        let samples = &points[offset..stop.max(offset)];
        let secondary = self.series.secondary;
        let present = |index: usize| {
            let p = points[index];
            p.y.is_some_and(|y| c.point(p.x, y, secondary).is_some())
                && (spans.is_empty() || spans[index].is_some())
        };
        let mut index = 0usize;
        while index < samples.len() {
            if !present(index + offset) {
                index += 1;
                continue;
            }
            let first = index;
            while index < samples.len() && present(index + offset) {
                index += 1;
            }
            let range = first + offset..index + offset;
            let quota = (budget.saturating_mul(range.len()) / samples.len().max(1)).max(4);
            let selected = representatives(points, spans, range, quota);
            let mut edge: Vec<Point> = Vec::new();
            let mut bottom = Vec::new();
            for sample_index in selected {
                let sample = points[sample_index];
                let raw = sample.y.unwrap();
                let span = spans.get(sample_index).copied().flatten();
                let Some(position) = self.point(sample.x, span.map_or(raw, |span| span.high))
                else {
                    continue;
                };
                if let Some(before) = edge.last().copied() {
                    if style != LineStyle::Linear {
                        let corner = if (style == LineStyle::StepAfter) != c.horizontal {
                            Point::new(position.x, before.y)
                        } else {
                            Point::new(before.x, position.y)
                        };
                        edge.push(corner);
                    }
                }
                edge.push(position);
                if let Some(span) = span
                    && let Some(base) =
                        self.point(sample.x, c.baseline(self.series.secondary, span.low))
                {
                    bottom.push(base);
                }
                if c.within(position) {
                    self.mark(
                        sample.key.unwrap_or(sample_index as u64),
                        sample.x,
                        self.y_format.format(raw),
                        position,
                        Region::Point(7.0),
                        true,
                    );
                }
            }
            if edge.len() > 1 {
                if !bottom.is_empty() {
                    let filled = edge
                        .iter()
                        .copied()
                        .chain(bottom.into_iter().rev())
                        .collect();
                    self.polygon(filled, self.color.with_alpha(98), None);
                }
                self.run(&edge);
            } else if let Some(&point) = edge.first().filter(|&&point| c.within(point)) {
                self.frame.push(dot(point, 2.3, self.color));
            }
        }
    }

    fn scatter(&mut self, rows: &[Sample]) {
        let c = self.coordinates;
        let bubble = matches!(self.series.data, SeriesData::Bubble(_));
        let lollipop = matches!(self.series.data, SeriesData::Lollipop(_));
        let max_weight = rows
            .iter()
            .map(|sample| sample.weight)
            .filter(|v| v.is_finite())
            .fold(1.0_f64, f64::max);
        for (index, &sample) in rows.iter().enumerate() {
            let Some(y) = sample.y else {
                continue;
            };
            let Some(point) = self.point(sample.x, y).filter(|point| c.within(*point)) else {
                continue;
            };
            let radius = if bubble {
                2.0 + 13.0 * crate::stats::sqrt((sample.weight / max_weight).clamp(0.0, 1.0)) as f32
            } else {
                3.6
            };
            if lollipop
                && let Some(base) = self.point(sample.x, c.baseline(self.series.secondary, 0.0))
                && let Some((from, to)) = clip_line(c.plot, base, point)
            {
                self.frame.line(from, to, self.color, 2.0);
            }
            self.frame.push(dot(
                point,
                radius,
                self.color
                    .with_alpha(if bubble { 179 } else { self.color.a }),
            ));
            let value = if bubble {
                format!(
                    "{} · size {}",
                    self.y_format.format(y),
                    number(sample.weight)
                )
            } else {
                self.y_format.format(y)
            };
            self.mark(
                sample.key.unwrap_or(index as u64),
                sample.x,
                value,
                point,
                Region::Point(radius.max(7.0)),
                false,
            );
        }
    }

    fn bar(
        &mut self,
        x: f64,
        span: Span,
        width: f32,
        shift: f32,
        key: u64,
        raw: f64,
        fill: Color,
    ) -> Option<Point> {
        let c = self.coordinates;
        let a = self.point(x, c.baseline(self.series.secondary, span.low))?;
        let b = self.point(x, c.baseline(self.series.secondary, span.high))?;
        let start = c.category_offset(a, shift - width / 2.0);
        let end = c.category_offset(b, shift + width / 2.0);
        let mut box_ = rect(start, end);
        box_.width = box_.width.max(1.0);
        box_.height = box_.height.max(1.0);
        box_ = box_.intersection(c.plot);
        if box_.width <= 0.0 || box_.height <= 0.0 {
            return None;
        }
        self.frame.push(Graphic::Rect {
            bounds: box_,
            radius: 1.5,
            fill,
        });
        let center = Point::new(box_.x + box_.width / 2.0, box_.y + box_.height / 2.0);
        let end = if c.horizontal {
            Point::new(b.x.clamp(c.plot.x, c.plot.x + c.plot.width), center.y)
        } else {
            Point::new(center.x, b.y.clamp(c.plot.y, c.plot.y + c.plot.height))
        };
        let value = if matches!(self.series.data, SeriesData::Bars(_, BarMode::Percent)) {
            format!(
                "{} · {:.1}%",
                number(raw),
                (span.high - span.low).abs() * 100.0
            )
        } else {
            self.y_format.format(raw)
        };
        self.mark(key, x, value, end, Region::Rect(box_), false);
        Some(end)
    }

    fn range(&mut self, ranges: &[RangeSample]) {
        let c = self.coordinates;
        let band = matches!(self.series.data, SeriesData::Band(_));
        let (mut high, mut low) = (Vec::new(), Vec::new());
        for (index, data) in ranges.iter().enumerate() {
            let pair = if data.low <= data.high {
                self.point(data.x, data.low)
                    .zip(self.point(data.x, data.high))
            } else {
                None
            };
            let Some((a, b)) = pair else {
                self.flush_band(&mut high, &mut low);
                continue;
            };
            if band {
                high.push(b);
                low.push(a);
            } else {
                self.clipped_line(a, b, self.color, 1.5);
                let cap = self.slot.min(22.0) * 0.25;
                for end in [a, b] {
                    self.clipped_line(
                        c.category_offset(end, -cap),
                        c.category_offset(end, cap),
                        self.color,
                        1.5,
                    );
                }
            }
            let middle = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            if c.within(middle) {
                self.mark(
                    index as u64,
                    data.x,
                    format!(
                        "{} – {}",
                        self.y_format.format(data.low),
                        self.y_format.format(data.high)
                    ),
                    middle,
                    Region::Point(7.0),
                    band,
                );
            }
        }
        self.flush_band(&mut high, &mut low);
    }

    fn flush_band(&mut self, high: &mut Vec<Point>, low: &mut Vec<Point>) {
        if high.len() > 1 {
            let region = high
                .iter()
                .copied()
                .chain(low.iter().copied().rev())
                .collect();
            self.polygon(region, self.color.with_alpha(80), None);
            self.run(high);
            self.run(low);
        }
        high.clear();
        low.clear();
    }

    fn clipped_line(&mut self, a: Point, b: Point, color: Color, width: f32) {
        if let Some((a, b)) = clip_line(self.frame.plot, a, b) {
            self.frame.line(a, b, color, width);
        }
    }

    fn waterfall(&mut self, steps: &[WaterfallStep], spans: &[Option<Span>]) {
        let c = self.coordinates;
        let width = self.slot * 0.62;
        let mut previous: Option<Span> = None;
        for (index, (step, span)) in steps.iter().zip(spans).enumerate() {
            let Some(span) = *span else {
                previous = None;
                continue;
            };
            let fill = match step.value {
                WaterfallValue::Total => self.color,
                WaterfallValue::Change(value) if value < 0.0 => self.frame.colors.negative,
                _ => self.frame.colors.positive,
            };
            if index > 0
                && let Some(previous) = previous
                && let Some(a) = self.point(steps[index - 1].x, previous.high)
                && let Some(b) = self.point(step.x, previous.high)
            {
                self.clipped_line(
                    c.category_offset(a, width / 2.),
                    c.category_offset(b, -width / 2.),
                    self.frame.colors.axis,
                    1.0,
                );
            }
            self.bar(
                step.x,
                span,
                width,
                0.0,
                index as u64,
                match step.value {
                    WaterfallValue::Change(value) => value,
                    WaterfallValue::Total => span.high,
                },
                fill,
            );
            previous = Some(span);
        }
    }

    fn candles(&mut self, rows: &[Candle]) {
        let c = self.coordinates;
        let width = self.slot * 0.55;
        let ohlc = matches!(self.series.data, SeriesData::Ohlc(_));
        for (index, row) in rows.iter().enumerate().filter(|(_, row)| row.valid()) {
            let (Some(low), Some(high)) = (self.point(row.x, row.low), self.point(row.x, row.high))
            else {
                continue;
            };
            let (Some(open), Some(close)) =
                (self.point(row.x, row.open), self.point(row.x, row.close))
            else {
                continue;
            };
            let color = if row.close >= row.open {
                self.frame.colors.positive
            } else {
                self.frame.colors.negative
            };
            self.clipped_line(low, high, color, 1.4);
            if ohlc {
                self.clipped_line(c.category_offset(open, -width / 2.0), open, color, 2.0);
                self.clipped_line(close, c.category_offset(close, width / 2.0), color, 2.0);
            } else {
                let mut bounds = rect(
                    c.category_offset(open, -width / 2.0),
                    c.category_offset(close, width / 2.0),
                );
                bounds.width = bounds.width.max(1.5);
                bounds.height = bounds.height.max(1.5);
                let bounds = bounds.intersection(c.plot);
                self.frame.push(Graphic::Rect {
                    bounds,
                    radius: 0.5,
                    fill: color,
                });
            }
            let bounds = rect(
                c.category_offset(low, -width / 2.0),
                c.category_offset(high, width / 2.0),
            )
            .intersection(c.plot);
            if c.within(close) {
                self.mark(
                    index as u64,
                    row.x,
                    format!(
                        "O {} · H {} · L {} · C {}",
                        number(row.open),
                        number(row.high),
                        number(row.low),
                        number(row.close)
                    ),
                    close,
                    Region::Rect(bounds),
                    true,
                );
            }
        }
    }

    fn boxes(&mut self, rows: &[BoxSample]) {
        let c = self.coordinates;
        let width = self.slot * 0.56;
        for (index, row) in rows.iter().enumerate().filter(|(_, row)| row.valid()) {
            let [Some(low), Some(q1), Some(median), Some(q3), Some(high)] =
                [row.low, row.q1, row.median, row.q3, row.high]
                    .map(|value| self.point(row.x, value))
            else {
                continue;
            };
            self.clipped_line(low, q1, self.color, 1.3);
            self.clipped_line(q3, high, self.color, 1.3);
            for end in [low, high] {
                self.clipped_line(
                    c.category_offset(end, -width / 3.),
                    c.category_offset(end, width / 3.),
                    self.color,
                    1.3,
                );
            }
            let bounds = rect(
                c.category_offset(q1, -width / 2.),
                c.category_offset(q3, width / 2.),
            )
            .intersection(c.plot);
            self.frame.push(Graphic::Rect {
                bounds,
                radius: 2.0,
                fill: self.color.with_alpha(134),
            });
            self.clipped_line(
                c.category_offset(median, -width / 2.),
                c.category_offset(median, width / 2.),
                self.color,
                2.1,
            );
            if c.within(median) {
                self.mark(
                    index as u64,
                    row.x,
                    format!(
                        "Median {} · Q1 {} · Q3 {}",
                        number(row.median),
                        number(row.q1),
                        number(row.q3)
                    ),
                    median,
                    Region::Rect(bounds),
                    false,
                );
            }
        }
    }

    fn violins(&mut self, rows: &[ViolinSample<'_>]) {
        let c = self.coordinates;
        for (index, row) in rows.iter().enumerate() {
            let max = row
                .density
                .iter()
                .map(|(_, density)| *density)
                .filter(|n| n.is_finite())
                .fold(0.0_f64, f64::max);
            if max <= 0.0 {
                continue;
            }
            let mut upper = Vec::new();
            let mut lower = Vec::new();
            for &(y, density) in row.density {
                if !density.is_finite() {
                    continue;
                }
                if let Some(point) = self.point(row.x, y) {
                    let width = (density.max(0.0) / max) as f32 * self.slot * 0.4;
                    upper.push(c.category_offset(point, width));
                    lower.push(c.category_offset(point, -width));
                }
            }
            let shape = self.polygon(
                upper.into_iter().chain(lower.into_iter().rev()).collect(),
                self.color.with_alpha(143),
                Some(self.stroke()),
            );
            if let Some(&(value, _)) = row.density.get(row.density.len() / 2)
                && let Some(center) = self.point(row.x, value).filter(|point| c.within(*point))
                && shape.len() >= 3
            {
                self.mark(
                    index as u64,
                    row.x,
                    format!("{} density samples", row.density.len()),
                    center,
                    Region::Shape(shape),
                    false,
                );
            }
        }
    }
}

pub(crate) fn clip_line(rect: Rect, a: Point, b: Point) -> Option<(Point, Point)> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let (mut t0, mut t1) = (0.0_f32, 1.0_f32);
    for (p, q) in [
        (-dx, a.x - rect.x),
        (dx, rect.x + rect.width - a.x),
        (-dy, a.y - rect.y),
        (dy, rect.y + rect.height - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else if p < 0.0 {
            t0 = t0.max(q / p);
        } else {
            t1 = t1.min(q / p);
        }
        if t0 > t1 {
            return None;
        }
    }
    let point = |t| Point::new(a.x + t * dx, a.y + t * dy);
    Some((point(t0), point(t1)))
}

pub(crate) fn clip_polygon(rect: Rect, mut polygon: Vec<Point>) -> Vec<Point> {
    for (vertical, low, edge) in [
        (true, true, rect.x),
        (true, false, rect.x + rect.width),
        (false, true, rect.y),
        (false, false, rect.y + rect.height),
    ] {
        let Some(mut previous) = polygon.last().copied() else {
            break;
        };
        let previous_points = core::mem::take(&mut polygon);
        let coordinate = |p: Point| if vertical { p.x } else { p.y };
        let inside = |p| {
            if low {
                coordinate(p) >= edge
            } else {
                coordinate(p) <= edge
            }
        };
        for current in previous_points {
            let (a, b) = (inside(previous), inside(current));
            if a != b {
                let t =
                    (edge - coordinate(previous)) / (coordinate(current) - coordinate(previous));
                polygon.push(Point::new(
                    previous.x + (current.x - previous.x) * t,
                    previous.y + (current.y - previous.y) * t,
                ));
            }
            if b {
                polygon.push(current);
            }
            previous = current;
        }
    }
    polygon
}

/// Retain extremal samples in their original order and reserve both endpoints.
fn representatives(
    points: &[Sample],
    spans: &[Option<Span>],
    run: core::ops::Range<usize>,
    budget: usize,
) -> Vec<usize> {
    if run.len() <= budget {
        return run.collect();
    }
    let bucket = run.len().div_ceil((budget / 4).max(1));
    let mut output = Vec::with_capacity(budget);
    let value = |i: usize| {
        spans
            .get(i)
            .and_then(|span| *span)
            .map_or(points[i].y.unwrap(), |span| span.high)
    };
    for first in (run.start..run.end).step_by(bucket) {
        let end = (first + bucket).min(run.end);
        let (mut low, mut high) = (first, first);
        for index in first + 1..end {
            if value(index) < value(low) {
                low = index;
            }
            if value(index) > value(high) {
                high = index;
            }
        }
        let mut retained = [first, low, high, end - 1];
        retained.sort_unstable();
        for index in retained {
            if output.last() != Some(&index) {
                output.push(index);
            }
        }
    }
    output
}
