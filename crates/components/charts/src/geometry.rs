use alloc::{format, string::String, vec::Vec};

use ffcrate::{
    Color, ColorRole, Drawing, Graphic, Hue, Point, Rect, Size, Stroke, TextAnchor, Theme,
};

use crate::{ChartState, Domain, Scale, scales};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MarkId {
    pub series: u64,
    pub item: u64,
}

impl MarkId {
    pub const fn new(series: u64, item: u64) -> Self {
        Self { series, item }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub id: MarkId,
    pub series: String,
    pub label: String,
    pub value: String,
    pub color: Color,
    pub position: Point,
}

impl Mark {
    pub(crate) fn description(&self) -> String {
        format!("{} · {} · {}", self.series, self.label, self.value)
    }
}

#[derive(Clone, Debug)]
pub struct LegendEntry {
    pub id: u64,
    pub label: String,
    pub color: Color,
}

#[derive(Clone, Copy)]
pub struct ChartColors {
    pub background: Color,
    pub grid: Color,
    pub axis: Color,
    pub foreground: Color,
    pub cursor: Color,
    pub positive: Color,
    pub negative: Color,
    pub series: [Color; 8],
}

impl ChartColors {
    pub fn for_theme(theme: Theme) -> Self {
        let shade = if theme == Theme::Dark { 400 } else { 650 };
        Self {
            background: ColorRole::Surface.resolve(theme),
            grid: ColorRole::Border.resolve(theme),
            axis: ColorRole::Secondary.resolve(theme),
            foreground: ColorRole::Text.resolve(theme),
            cursor: ColorRole::Focus.resolve(theme),
            positive: ColorRole::Positive.resolve(theme),
            negative: ColorRole::Danger.resolve(theme),
            series: [
                Hue::Steel,
                Hue::Copper,
                Hue::Teal,
                Hue::Violet,
                Hue::Amber,
                Hue::Rose,
                Hue::Cyan,
                Hue::Lime,
            ]
            .map(|hue| hue.color(shade)),
        }
    }

    pub(crate) fn series(self, index: usize) -> Color {
        self.series[index % self.series.len()]
    }
}

pub(crate) enum Region {
    Point(f32),
    Rect(Rect),
    Shape(Vec<Point>),
}

impl Region {
    fn contains(&self, point: Point, center: Point) -> bool {
        match self {
            Self::Point(r) => squared(point, center) <= r * r,
            Self::Rect(rect) => rect.contains(point),
            Self::Shape(points) => polygon_contains(points, point),
        }
    }
}

pub(crate) fn polygon_contains(points: &[Point], point: Point) -> bool {
    let mut inside = false;
    for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
        if (a.y > point.y) != (b.y > point.y)
            && point.x < a.x + (b.x - a.x) * (point.y - a.y) / (b.y - a.y)
        {
            inside = !inside;
        }
    }
    inside
}

pub(crate) fn squared(a: Point, b: Point) -> f32 {
    let (dx, dy) = (a.x - b.x, a.y - b.y);
    dx * dx + dy * dy
}

struct Target {
    mark: Mark,
    region: Region,
    snap: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct RangeAxis {
    pub domain: Domain,
    pub scale: Scale,
    pub horizontal: bool,
}

impl RangeAxis {
    pub fn value(self, plot: Rect, point: Point) -> Option<f64> {
        let t = if self.horizontal {
            (point.y - plot.y) / plot.height
        } else {
            (point.x - plot.x) / plot.width
        };
        self.scale.value(self.domain, f64::from(t.clamp(0.0, 1.0)))
    }
}

/// Prepared geometry and hit targets. Reuse it while the data, size, axes and
/// series visibility are unchanged. Hover and selection can update independently.
pub struct ChartFrame {
    pub(crate) size: Size,
    pub(crate) plot: Rect,
    pub(crate) colors: ChartColors,
    pub(crate) shapes: Vec<Graphic>,
    pub(crate) range: Option<RangeAxis>,
    pub(crate) legend: Vec<LegendEntry>,
    targets: Vec<Target>,
}

impl ChartFrame {
    pub(crate) fn new(size: Size, colors: ChartColors) -> Self {
        Self {
            size,
            colors,
            plot: Rect::new(0., 0., size.width, size.height),
            range: None,
            shapes: alloc::vec![Graphic::Rect {
                bounds: Rect::new(0., 0., size.width, size.height),
                radius: 0.,
                fill: colors.background,
            }],
            targets: Vec::new(),
            legend: Vec::new(),
        }
    }

    pub fn plot_bounds(&self) -> Rect {
        self.plot
    }
    pub fn legend(&self) -> &[LegendEntry] {
        &self.legend
    }

    pub fn marks(&self) -> impl ExactSizeIterator<Item = &Mark> {
        self.targets.iter().map(|target| &target.mark)
    }

    pub fn mark(&self, id: MarkId) -> Option<&Mark> {
        self.marks().find(|mark| mark.id == id)
    }

    pub fn hit_test(&self, point: Point) -> Option<&Mark> {
        if !self.plot.contains(point) {
            return None;
        }
        if let Some(hit) = self
            .targets
            .iter()
            .rev()
            .find(|target| target.region.contains(point, target.mark.position))
        {
            return Some(&hit.mark);
        }
        let axis = self.range?;
        self.targets
            .iter()
            .filter(|target| target.snap)
            .min_by(|a, b| {
                let distance = |target: &Target| {
                    let position = target.mark.position;
                    let along = if axis.horizontal {
                        (position.y - point.y).abs()
                    } else {
                        (position.x - point.x).abs()
                    };
                    (along, squared(point, position))
                };
                let (a1, a2) = distance(a);
                let (b1, b2) = distance(b);
                a1.total_cmp(&b1).then_with(|| a2.total_cmp(&b2))
            })
            .map(|target| &target.mark)
    }

    pub fn drawing(&self, state: &ChartState) -> Drawing {
        let mut graphics = self.shapes.clone();
        if let (Some(range), Some(axis)) = (state.brush_preview(), self.range) {
            if let (Some(a), Some(b)) = (
                axis.scale.unit(axis.domain, range.min()),
                axis.scale.unit(axis.domain, range.max()),
            ) {
                let a = a.clamp(0.0, 1.0) as f32;
                let b = b.clamp(0.0, 1.0) as f32;
                let r = self.plot;
                let bounds = if axis.horizontal {
                    Rect::new(r.x, r.y + r.height * a, r.width, r.height * (b - a))
                } else {
                    Rect::new(r.x + r.width * a, r.y, r.width * (b - a), r.height)
                };
                graphics.push(Graphic::Rect {
                    bounds,
                    radius: 0.0,
                    fill: self.colors.cursor.with_alpha(52),
                });
            }
        }
        if let Some(mark) = state.active_mark().and_then(|id| self.mark(id)) {
            let p = mark.position;
            let r = self.plot;
            if let Some(axis) = self.range {
                let points = if axis.horizontal {
                    [Point::new(r.x, p.y), Point::new(r.x + r.width, p.y)]
                } else {
                    [Point::new(p.x, r.y), Point::new(p.x, r.y + r.height)]
                };
                graphics.push(Graphic::line(points, Stroke::new(self.colors.cursor, 1.0)));
            }
            graphics.push(dot(p, 5.5, self.colors.background));
            graphics.push(dot(p, 3.6, mark.color));
            let width = self.size.width.min(228.0) - 12.0;
            let left = (p.x + 10.0).min(self.size.width - width - 6.0).max(6.0);
            let top = (p.y - 53.0).max(6.0);
            let ink = self.colors.foreground;
            graphics.push(Graphic::Rect {
                bounds: Rect::new(left - 1.0, top - 1.0, width + 2.0, 46.0),
                radius: 7.0,
                fill: self.colors.cursor.with_alpha(135),
            });
            graphics.push(Graphic::Rect {
                bounds: Rect::new(left, top, width, 44.0),
                radius: 6.0,
                fill: self.colors.background,
            });
            let detail = format!("{} · {}", mark.series, mark.label);
            graphics.push(text(
                Point::new(left + 9.0, top + 13.0),
                fit_text(&detail, width - 18.0, 11.0),
                11.0,
                ink,
                TextAnchor::Start,
                false,
            ));
            graphics.push(text(
                Point::new(left + 9.0, top + 31.0),
                fit_text(&mark.value, width - 18.0, 13.0),
                13.0,
                ink,
                TextAnchor::Start,
                true,
            ));
        }
        Drawing::new(self.size, graphics)
    }

    pub(crate) fn legend_entry(&mut self, id: u64, name: &str, color: Color) {
        if self.legend.iter().all(|entry| entry.id != id) {
            self.legend.push(LegendEntry {
                id,
                label: name.into(),
                color,
            });
        }
    }

    pub(crate) fn push(&mut self, graphic: Graphic) {
        self.shapes.push(graphic);
    }

    pub(crate) fn target(&mut self, mark: Mark, region: Region, snap: bool) {
        self.targets.push(Target { mark, region, snap });
    }

    pub(crate) fn line(&mut self, a: Point, b: Point, color: Color, width: f32) {
        self.push(Graphic::line([a, b], Stroke::new(color, width)));
    }

    pub(crate) fn labels(&mut self, point: Point, value: impl Into<String>, anchor: TextAnchor) {
        self.push(text(point, value, 11.0, self.colors.axis, anchor, false));
    }
}

pub(crate) fn text(
    at: Point,
    content: impl Into<String>,
    size: f32,
    fill: Color,
    anchor: TextAnchor,
    bold: bool,
) -> Graphic {
    Graphic::Text {
        at,
        content: content.into(),
        size,
        fill,
        anchor,
        bold,
    }
}

pub(crate) fn dot(point: Point, radius: f32, fill: Color) -> Graphic {
    Graphic::Ellipse {
        bounds: Rect::new(
            point.x - radius,
            point.y - radius,
            radius * 2.0,
            radius * 2.0,
        ),
        fill,
    }
}

pub(crate) fn rect(a: Point, b: Point) -> Rect {
    Rect::new(
        a.x.min(b.x),
        a.y.min(b.y),
        (a.x - b.x).abs(),
        (a.y - b.y).abs(),
    )
}

pub(crate) fn radial(center: Point, radius: f32, angle: f64) -> Point {
    let (sin, cos) = scales::sin_cos(angle);
    Point::new(center.x + cos * radius, center.y + sin * radius)
}

pub(crate) fn fit_text(value: &str, width: f32, font: f32) -> String {
    let limit = (width / (font * 0.66)).max(1.0) as usize;
    if value.chars().count() <= limit {
        return value.into();
    }
    let mut text: String = value.chars().take(limit - 1).collect();
    text.push('…');
    text
}
