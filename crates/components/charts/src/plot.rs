use alloc::{string::String, vec::Vec};

use ffcrate::{Color, Point};

use crate::{
    Axis, Cartesian, ChartFrame, ChartState, DataRow, Domain, Mark, MarkId, geometry::Region,
};

mod matrix;
mod network;
mod radial;
mod spatial;

#[derive(Clone)]
pub enum Plot<'a> {
    Cartesian(Cartesian<'a>),
    Heatmap(Heatmap<'a>),
    Timeline(Timeline<'a>),
    Pie(Pie<'a>),
    Treemap(&'a [Hierarchy<'a>]),
    Sunburst(&'a [Hierarchy<'a>]),
    Sankey(Sankey<'a>),
    Network(Network<'a>),
    Radar(Radar<'a>),
    Funnel(&'a [Slice<'a>]),
    Map(GeoMap<'a>),
    Surface(Surface<'a>),
    Bullet(Bullet<'a>),
}

macro_rules! plot_conversion {
    ($($type:ident => $variant:ident),+ $(,)?) => {
        $(impl<'a> From<$type<'a>> for Plot<'a> {
            fn from(value: $type<'a>) -> Self { Self::$variant(value) }
        })+
    };
}

plot_conversion!(
    Cartesian => Cartesian, Heatmap => Heatmap, Timeline => Timeline, Pie => Pie,
    Sankey => Sankey, Network => Network, Radar => Radar, GeoMap => Map, Surface => Surface,
    Bullet => Bullet,
);

impl Plot<'_> {
    pub(crate) fn draw(&self, frame: &mut ChartFrame, state: &ChartState, budget: usize) {
        match self {
            Self::Cartesian(plot) => plot.draw(frame, state, budget),
            Self::Heatmap(plot) => plot.draw(frame),
            Self::Timeline(plot) => plot.draw(frame, state),
            Self::Pie(plot) => plot.draw(frame, state),
            Self::Treemap(nodes) => radial::treemap(nodes, frame, state),
            Self::Sunburst(nodes) => radial::sunburst(nodes, frame, state),
            Self::Sankey(plot) => plot.draw(frame),
            Self::Network(plot) => plot.draw(frame, state),
            Self::Radar(plot) => plot.draw(frame, state),
            Self::Funnel(stages) => radial::funnel(stages, frame, state),
            Self::Map(plot) => plot.draw(frame),
            Self::Surface(plot) => plot.draw(frame),
            Self::Bullet(plot) => plot.draw(frame),
        }
    }

    pub(crate) fn rows(&self, output: &mut Vec<DataRow>) {
        match self {
            Self::Cartesian(plot) => plot.rows(output),
            Self::Heatmap(plot) => plot.rows(output),
            Self::Timeline(plot) => plot.rows(output),
            Self::Pie(plot) => radial::slice_rows(plot.slices, output),
            Self::Treemap(nodes) | Self::Sunburst(nodes) => radial::tree_rows(nodes, output),
            Self::Sankey(plot) => plot.rows(output),
            Self::Network(plot) => plot.rows(output),
            Self::Radar(plot) => plot.rows(output),
            Self::Funnel(stages) => radial::slice_rows(stages, output),
            Self::Map(plot) => plot.rows(output),
            Self::Surface(plot) => plot.rows(output),
            Self::Bullet(plot) => plot.rows(output),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub column: usize,
    pub row: usize,
    pub value: f64,
}

impl Cell {
    pub const fn new(column: usize, row: usize, value: f64) -> Self {
        Self { column, row, value }
    }
}

#[derive(Clone, Copy)]
pub struct Heatmap<'a> {
    pub cells: &'a [Cell],
    pub columns: &'a [&'a str],
    pub rows: &'a [&'a str],
    pub domain: Option<Domain>,
    pub colors: Option<[Color; 2]>,
    pub values: bool,
}

impl<'a> Heatmap<'a> {
    pub const fn new(columns: &'a [&'a str], rows: &'a [&'a str], cells: &'a [Cell]) -> Self {
        Self {
            cells,
            columns,
            rows,
            domain: None,
            colors: None,
            values: false,
        }
    }
    pub const fn domain(mut self, value: Domain) -> Self {
        self.domain = Some(value);
        self
    }
    pub const fn colors(mut self, low: Color, high: Color) -> Self {
        self.colors = Some([low, high]);
        self
    }
    pub const fn values(mut self, show: bool) -> Self {
        self.values = show;
        self
    }
}

#[derive(Clone, Copy)]
pub struct Interval<'a> {
    pub id: u64,
    pub label: &'a str,
    pub lane: usize,
    pub track: u8,
    pub start: f64,
    pub end: f64,
    pub series: u64,
    pub category: &'a str,
    pub color: Option<Color>,
}

impl<'a> Interval<'a> {
    pub const fn new(id: u64, label: &'a str, lane: usize, start: f64, end: f64) -> Self {
        Self {
            id,
            label,
            lane,
            track: 0,
            start,
            end,
            series: 0,
            category: "Interval",
            color: None,
        }
    }
    pub const fn track(mut self, value: u8) -> Self {
        self.track = value;
        self
    }
    pub const fn category(mut self, id: u64, name: &'a str) -> Self {
        self.series = id;
        self.category = name;
        self
    }
    pub const fn color(mut self, value: Color) -> Self {
        self.color = Some(value);
        self
    }
}

#[derive(Clone, Copy)]
pub struct Timeline<'a> {
    pub lanes: &'a [&'a str],
    pub intervals: &'a [Interval<'a>],
    pub axis: Axis<'a>,
}

impl<'a> Timeline<'a> {
    pub fn new(lanes: &'a [&'a str], intervals: &'a [Interval<'a>]) -> Self {
        Self {
            lanes,
            intervals,
            axis: Axis::default(),
        }
    }
    pub fn axis(mut self, axis: Axis<'a>) -> Self {
        self.axis = axis;
        self
    }
}

#[derive(Clone, Copy)]
pub struct Slice<'a> {
    pub id: u64,
    pub label: &'a str,
    pub value: f64,
    pub color: Option<Color>,
}

impl<'a> Slice<'a> {
    pub const fn new(id: u64, label: &'a str, value: f64) -> Self {
        Self {
            id,
            label,
            value,
            color: None,
        }
    }
    pub const fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
}

#[derive(Clone, Copy)]
pub struct Pie<'a> {
    pub slices: &'a [Slice<'a>],
    pub hole: f32,
}

impl<'a> Pie<'a> {
    pub const fn new(slices: &'a [Slice<'a>]) -> Self {
        Self { slices, hole: 0.0 }
    }
    pub fn hole(mut self, fraction: f32) -> Self {
        if fraction.is_finite() {
            self.hole = fraction.clamp(0.0, 0.85);
        }
        self
    }
}

#[derive(Clone, Copy)]
pub struct Hierarchy<'a> {
    pub id: u64,
    pub label: &'a str,
    pub value: f64,
    pub children: &'a [Hierarchy<'a>],
}

impl<'a> Hierarchy<'a> {
    pub const fn leaf(id: u64, label: &'a str, value: f64) -> Self {
        Self {
            id,
            label,
            value,
            children: &[],
        }
    }
    pub const fn branch(id: u64, label: &'a str, children: &'a [Hierarchy<'a>]) -> Self {
        Self {
            id,
            label,
            value: 0.0,
            children,
        }
    }
}

#[derive(Clone, Copy)]
pub struct RadarSeries<'a> {
    pub id: u64,
    pub label: &'a str,
    pub values: &'a [f64],
    pub color: Option<Color>,
}

#[derive(Clone, Copy)]
pub struct Radar<'a> {
    pub spokes: &'a [&'a str],
    pub series: &'a [RadarSeries<'a>],
    pub domain: Domain,
}

impl<'a> Radar<'a> {
    pub const fn new(spokes: &'a [&'a str], series: &'a [RadarSeries<'a>]) -> Self {
        Self {
            spokes,
            series,
            domain: Domain::UNIT,
        }
    }
    pub const fn domain(mut self, value: Domain) -> Self {
        self.domain = value;
        self
    }
}

#[derive(Clone, Copy)]
pub struct FlowNode<'a> {
    pub id: u64,
    pub name: &'a str,
    pub column: u16,
}

#[derive(Clone, Copy)]
pub struct FlowLink {
    pub id: u64,
    pub source: u64,
    pub target: u64,
    pub value: f64,
}

/// A flow diagram with explicitly ordered columns. Valid links connect an earlier
/// column to a later one and have a positive weight.
#[derive(Clone, Copy)]
pub struct Sankey<'a> {
    pub nodes: &'a [FlowNode<'a>],
    pub links: &'a [FlowLink],
}

impl<'a> Sankey<'a> {
    pub const fn new(nodes: &'a [FlowNode<'a>], links: &'a [FlowLink]) -> Self {
        Self { nodes, links }
    }
}

#[derive(Clone, Copy)]
pub struct NetworkNode<'a> {
    pub id: u64,
    pub label: &'a str,
    /// Optional normalized position. Otherwise the node is placed on a circle.
    pub position: Option<Point>,
    pub weight: f32,
    pub color: Option<Color>,
}

#[derive(Clone, Copy)]
pub struct NetworkLink {
    pub source: u64,
    pub target: u64,
    pub weight: f32,
}

#[derive(Clone, Copy)]
pub struct Network<'a> {
    pub nodes: &'a [NetworkNode<'a>],
    pub links: &'a [NetworkLink],
}

impl<'a> Network<'a> {
    pub const fn new(nodes: &'a [NetworkNode<'a>], links: &'a [NetworkLink]) -> Self {
        Self { nodes, links }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GeoPoint {
    pub longitude: f64,
    pub latitude: f64,
}

impl GeoPoint {
    pub const fn new(longitude: f64, latitude: f64) -> Self {
        Self {
            longitude,
            latitude,
        }
    }
}

#[derive(Clone, Copy)]
pub struct GeoArea<'a> {
    pub id: u64,
    pub name: &'a str,
    pub polygon: &'a [GeoPoint],
    pub value: f64,
}

#[derive(Clone, Copy)]
pub struct GeoMarker<'a> {
    pub id: u64,
    pub name: &'a str,
    pub point: GeoPoint,
    pub value: f64,
}

#[derive(Clone, Copy)]
pub struct GeoMap<'a> {
    pub areas: &'a [GeoArea<'a>],
    pub markers: &'a [GeoMarker<'a>],
    pub longitude: Option<Domain>,
    pub latitude: Option<Domain>,
}

impl<'a> GeoMap<'a> {
    pub const fn new(areas: &'a [GeoArea<'a>]) -> Self {
        Self {
            areas,
            markers: &[],
            longitude: None,
            latitude: None,
        }
    }
    pub const fn markers(mut self, markers: &'a [GeoMarker<'a>]) -> Self {
        self.markers = markers;
        self
    }
    pub const fn extent(mut self, longitude: Domain, latitude: Domain) -> Self {
        self.longitude = Some(longitude);
        self.latitude = Some(latitude);
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vertex {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Triangle(pub [usize; 3]);

/// An orthographic, CPU-rendered triangular mesh with depth-sorted faces.
#[derive(Clone, Copy)]
pub struct Surface<'a> {
    pub vertices: &'a [Vertex],
    pub faces: &'a [Triangle],
    pub azimuth: f64,
    pub elevation: f64,
}

impl<'a> Surface<'a> {
    pub fn new(vertices: &'a [Vertex], faces: &'a [Triangle]) -> Self {
        Self {
            vertices,
            faces,
            azimuth: 0.72,
            elevation: 0.62,
        }
    }
    pub fn camera(mut self, azimuth: f64, elevation: f64) -> Self {
        if azimuth.is_finite() && elevation.is_finite() {
            self.azimuth = azimuth;
            self.elevation = elevation.clamp(0.0, core::f64::consts::FRAC_PI_2);
        }
        self
    }
}

#[derive(Clone, Copy)]
pub struct BulletBand {
    pub end: f64,
    pub color: Color,
}

/// A horizontal KPI bar with qualitative bands and a target marker.
#[derive(Clone, Copy)]
pub struct Bullet<'a> {
    pub value: f64,
    pub target: f64,
    pub domain: Domain,
    pub bands: &'a [BulletBand],
    pub axis: Axis<'a>,
}

impl<'a> Bullet<'a> {
    pub fn new(value: f64, target: f64, domain: Domain) -> Self {
        Self {
            value,
            target,
            domain,
            bands: &[],
            axis: Axis::default(),
        }
    }
    pub fn bands(mut self, bands: &'a [BulletBand]) -> Self {
        self.bands = bands;
        self
    }
    pub fn axis(mut self, axis: Axis<'a>) -> Self {
        self.axis = axis;
        self
    }
}

fn target(
    frame: &mut ChartFrame,
    id: MarkId,
    series: &str,
    label: impl Into<String>,
    value: impl Into<String>,
    position: Point,
    color: Color,
    region: Region,
) {
    frame.target(
        Mark {
            id,
            series: series.into(),
            label: label.into(),
            value: value.into(),
            color,
            position,
        },
        region,
        false,
    );
}
