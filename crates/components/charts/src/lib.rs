#![no_std]

//! Typed chart series, geometry and views for native FFCrate and the DOM host.

extern crate alloc;

use alloc::{
    collections::BTreeSet,
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt::Write;

use ffcrate::{
    Action, ActionKind, Align, Button, ButtonSize, ColorRole, FlexWrap, Gesture, GestureConfig,
    GesturePhase, GestureRange, Model, Node, Point, Semantic, Size, TextAnchor, Theme, Track,
};

mod cartesian;
mod geometry;
mod plot;
mod scales;
mod stats;

pub use cartesian::{
    BarMode, BoxSample, Candle, Cartesian, LineStyle, RangeSample, Sample, Series, SeriesData,
    ViolinSample, WaterfallStep, WaterfallValue,
};
pub use geometry::{ChartColors, ChartFrame, LegendEntry, Mark, MarkId};
pub use plot::{
    Bullet, BulletBand, Cell, FlowLink, FlowNode, GeoArea, GeoMap, GeoMarker, GeoPoint, Heatmap,
    Hierarchy, Interval, Network, NetworkLink, NetworkNode, Pie, Plot, Radar, RadarSeries, Sankey,
    Slice, Surface, Timeline, Triangle, Vertex,
};
pub use scales::{Axis, AxisFormat, Domain, Scale};
pub use stats::{
    ControlLimits, ControlSeries, Histogram, HistogramBin, Pareto, ParetoReason, StatsError,
    violin_density,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataRow {
    pub series: String,
    pub label: String,
    pub value: String,
    pub details: String,
}

impl DataRow {
    pub(crate) fn new(
        series: &str,
        label: impl Into<String>,
        value: impl Into<String>,
        details: impl Into<String>,
    ) -> Self {
        Self {
            series: series.into(),
            label: label.into(),
            value: value.into(),
            details: details.into(),
        }
    }
}

/// View state belongs to the caller. It can be stored independently per window,
/// shared between chart views or reset when the dataset is replaced.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartState {
    hidden: BTreeSet<u64>,
    selected: Option<MarkId>,
    hovered: Option<MarkId>,
    zoom: Option<Domain>,
    selection: Option<Domain>,
    drag_origin: Option<f64>,
    drag_now: Option<f64>,
    show_table: bool,
    page: usize,
}

impl ChartState {
    pub fn is_visible(&self, series: u64) -> bool {
        !self.hidden.contains(&series)
    }
    pub fn set_visible(&mut self, series: u64, shown: bool) {
        if shown {
            self.hidden.remove(&series);
        } else {
            self.hidden.insert(series);
            self.selected = self.selected.filter(|mark| mark.series != series);
            self.hovered = self.hovered.filter(|mark| mark.series != series);
        }
    }

    pub fn selection(&self) -> Option<Domain> {
        self.selection
    }
    pub fn zoom(&self) -> Option<Domain> {
        self.zoom
    }
    pub fn set_zoom(&mut self, domain: Option<Domain>) {
        self.zoom = domain;
        self.selection = None;
        self.hovered = None;
    }
    pub fn selected(&self) -> Option<MarkId> {
        self.selected
    }
    pub fn select(&mut self, mark: Option<MarkId>) {
        self.selected = mark;
    }
    pub fn active_mark(&self) -> Option<MarkId> {
        self.hovered.or(self.selected)
    }
    pub fn show_table(&mut self, show: bool) {
        self.show_table = show;
        self.page = 0;
    }

    pub(crate) fn brush_preview(&self) -> Option<Domain> {
        self.drag_origin
            .zip(self.drag_now)
            .and_then(|(a, b)| Domain::new(a.min(b), a.max(b)))
            .or(self.selection)
    }

    pub fn load(model: &Model, window: u64, key: u64) -> Self {
        let get = |name| model.get(&format!("chart:{window}:{key}:{name}"));
        let mark = |text: &str| {
            let (series, item) = text.split_once('/')?;
            Some(MarkId::new(series.parse().ok()?, item.parse().ok()?))
        };
        let domain = |text: &str| {
            let (a, b) = text.split_once('/')?;
            Domain::new(a.parse().ok()?, b.parse().ok()?)
        };
        Self {
            hidden: get("hidden")
                .split(',')
                .filter_map(|n| n.parse().ok())
                .collect(),
            selected: mark(get("selected")),
            hovered: mark(get("hovered")),
            zoom: domain(get("zoom")),
            selection: domain(get("selection")),
            drag_origin: get("drag-origin").parse().ok(),
            drag_now: get("drag-now").parse().ok(),
            show_table: get("table") == "1",
            page: get("page").parse().unwrap_or(0),
        }
    }

    pub fn store(&self, model: &mut Model, window: u64, key: u64) {
        let mut set = |name, value| model.set(format!("chart:{window}:{key}:{name}"), value);
        let mark = |value: Option<MarkId>| {
            value.map_or_else(String::new, |mark| format!("{}/{}", mark.series, mark.item))
        };
        let domain = |value: Option<Domain>| {
            value.map_or_else(String::new, |value| {
                format!("{}/{}", value.min(), value.max())
            })
        };
        let mut hidden = String::new();
        for id in &self.hidden {
            write!(hidden, "{id},").unwrap();
        }
        set("hidden", hidden);
        set("selected", mark(self.selected));
        set("hovered", mark(self.hovered));
        set("zoom", domain(self.zoom));
        set("selection", domain(self.selection));
        set(
            "drag-origin",
            self.drag_origin.map_or_else(String::new, |n| n.to_string()),
        );
        set(
            "drag-now",
            self.drag_now.map_or_else(String::new, |n| n.to_string()),
        );
        set("table", if self.show_table { "1" } else { "" }.into());
        set("page", self.page.to_string());
    }
}

/// A chart with a shared geometry pass for Canvas, DOM and SVG export.
pub struct Chart<'a> {
    key: u64,
    action: u64,
    title: String,
    plot: Plot<'a>,
    size: Size,
    colors: ChartColors,
    legend: bool,
    brush: bool,
    toolbar: bool,
    point_budget: usize,
}

impl<'a> Chart<'a> {
    pub fn new(key: u64, action: u64, title: impl Into<String>, plot: impl Into<Plot<'a>>) -> Self {
        assert!(
            key > 0 && action > 0,
            "A chart needs a stable key and action"
        );
        Self {
            key,
            action,
            title: title.into(),
            plot: plot.into(),
            size: Size::new(620.0, 300.0),
            colors: ChartColors::for_theme(Theme::Light),
            legend: true,
            brush: false,
            toolbar: true,
            point_budget: 0,
        }
    }

    pub fn size(mut self, width: f32, height: f32) -> Self {
        if width.is_finite() && height.is_finite() {
            self.size = Size::new(width.max(120.0), height.max(80.0));
        }
        self
    }
    pub fn theme(self, theme: Theme) -> Self {
        self.colors(ChartColors::for_theme(theme))
    }
    pub fn colors(mut self, colors: ChartColors) -> Self {
        self.colors = colors;
        self
    }
    pub fn legend(mut self, show: bool) -> Self {
        self.legend = show;
        self
    }
    pub fn brush(mut self, enabled: bool) -> Self {
        self.brush = enabled;
        self
    }
    pub fn toolbar(mut self, show: bool) -> Self {
        self.toolbar = show;
        self
    }
    /// Visible line samples per continuous series before decimation. Zero uses the plot's width.
    pub fn point_budget(mut self, count: usize) -> Self {
        self.point_budget = count;
        self
    }

    pub fn prepare(&self, state: &ChartState) -> ChartFrame {
        let mut frame = ChartFrame::new(self.size, self.colors);
        self.plot.draw(&mut frame, state, self.point_budget);
        if frame.marks().len() == 0 {
            frame.labels(
                Point::new(self.size.width / 2.0, self.size.height / 2.0),
                "No data in view",
                TextAnchor::Middle,
            );
        }
        frame
    }

    pub fn data(&self) -> Vec<DataRow> {
        let mut rows = Vec::new();
        self.plot.rows(&mut rows);
        rows
    }

    pub fn to_svg(&self, state: &ChartState) -> String {
        self.prepare(state).drawing(state).to_svg(&self.title)
    }

    pub fn to_csv(&self) -> String {
        self.csv(false)
    }

    /// CSV for pasting into spreadsheets, with formula-like labels marked as text.
    pub fn to_spreadsheet_csv(&self) -> String {
        self.csv(true)
    }

    fn csv(&self, spreadsheet: bool) -> String {
        let mut output = String::from("series,label,value,details\r\n");
        for row in self.data() {
            for (index, value) in [&row.series, &row.label, &row.value, &row.details]
                .into_iter()
                .enumerate()
            {
                if index != 0 {
                    output.push(',');
                }
                output.push('"');
                if spreadsheet
                    && (value.starts_with(['\t', '\r', '\n'])
                        || value
                            .trim_start_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}')
                            .starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠']))
                    && (index != 2 || !value.parse::<f64>().is_ok_and(f64::is_finite))
                {
                    output.push('\'');
                }
                for ch in value.chars() {
                    if ch == '"' {
                        output.push('"');
                    }
                    output.push(ch);
                }
                output.push('"');
            }
            output.push_str("\r\n");
        }
        output
    }

    pub fn render(&self, state: &ChartState) -> Node {
        self.render_prepared(&self.prepare(state), state)
    }

    pub fn render_prepared(&self, frame: &ChartFrame, state: &ChartState) -> Node {
        let mut root = Node::view().gap(8.0).named_component("Chart");
        if self.legend && !frame.legend().is_empty() {
            root = root.child(Node::row().gap(6.0).flex_wrap(FlexWrap::Wrap).children(
                frame.legend().iter().map(|entry| {
                    let visible = state.is_visible(entry.id);
                    Node::pressable()
                        .key(self.control_id(1, entry.id))
                        .action(self.action)
                        .align(Align::Center)
                        .height(31.0)
                        .gap(7.0)
                        .padding_xy(7.0, 2.0)
                        .background_role(ColorRole::Control)
                        .radius(6.0)
                        .selected(visible)
                        .accessible_name(format!("{} series", entry.label))
                        .child(
                            Node::spacer()
                                .width(10.0)
                                .height(10.0)
                                .radius(3.0)
                                .background(if visible {
                                    entry.color
                                } else {
                                    self.colors.grid
                                }),
                        )
                        .child(Node::label().text(&entry.label).font_size(12.0))
                }),
            ));
        }
        let mut plot = Node::drawing(frame.drawing(state))
            .key(self.key)
            .action(self.action)
            .background(self.colors.background)
            .accessible_name(&self.title)
            .on_gesture(Gesture::TAP, GesturePhase::Ended, self.action)
            .on_gesture(Gesture::HOVER, GesturePhase::Began, self.action)
            .on_gesture(Gesture::HOVER, GesturePhase::Changed, self.action)
            .on_gesture(Gesture::HOVER, GesturePhase::Ended, self.action);
        if self.brush && frame.range.is_some_and(|axis| !axis.horizontal) {
            plot = plot
                .gesture_config(GestureConfig {
                    pan_activation_x: Some(GestureRange::new(-6.0, 6.0)),
                    pan_failure_y: Some(GestureRange::new(-12.0, 12.0)),
                    max_pointers: 1,
                    ..GestureConfig::default()
                })
                .on_gesture(Gesture::PAN, GesturePhase::Began, self.action)
                .on_gesture(Gesture::PAN, GesturePhase::Changed, self.action)
                .on_gesture(Gesture::PAN, GesturePhase::Ended, self.action)
                .on_gesture(Gesture::PAN, GesturePhase::Cancelled, self.action);
        }
        root = root.child(plot);
        if let Some(mark) = state.selected.and_then(|id| frame.mark(id)) {
            root = root.child(
                Node::label()
                    .text(mark.description())
                    .font_size(12.0)
                    .wrap(true)
                    .color_role(ColorRole::Secondary)
                    .semantic(Semantic::Status),
            );
        }
        if self.toolbar {
            let mut controls = Node::row()
                .gap(6.0)
                .flex_wrap(FlexWrap::Wrap)
                .child(self.button(
                    1,
                    if state.show_table {
                        "Hide data"
                    } else {
                        "Show data"
                    },
                    true,
                ));
            if self.brush && frame.range.is_some() {
                controls = controls
                    .child(self.button(2, "Zoom to selection", state.selection.is_some()))
                    .child(self.button(
                        3,
                        "Reset zoom",
                        state.zoom.is_some() || state.selection.is_some(),
                    ));
            }
            root = root.child(controls);
        }
        if state.show_table {
            root = root.child(self.table(state));
        }
        root
    }

    pub fn update(&self, state: &mut ChartState, action: &Action) -> bool {
        if action.id != self.action {
            return false;
        }
        self.update_prepared(&self.prepare(state), state, action)
    }

    pub fn update_prepared(
        &self,
        frame: &ChartFrame,
        state: &mut ChartState,
        action: &Action,
    ) -> bool {
        if action.id != self.action {
            return false;
        }
        if action.target == self.key {
            return self.update_plot(frame, state, action);
        }
        if action.kind != ActionKind::Press {
            return false;
        }
        if let Some(entry) = frame
            .legend()
            .iter()
            .find(|entry| action.target == self.control_id(1, entry.id))
        {
            state.set_visible(entry.id, !state.is_visible(entry.id));
        } else if action.target == self.control_id(2, 1) {
            state.show_table(!state.show_table);
        } else if action.target == self.control_id(2, 2) {
            if let Some(selection) = state.selection {
                state.set_zoom(Some(selection));
            }
        } else if action.target == self.control_id(2, 3) {
            state.set_zoom(None);
        } else if action.target == self.control_id(2, 4) {
            state.page = state.page.saturating_sub(1);
        } else if action.target == self.control_id(2, 5) {
            state.page = state.page.saturating_add(1);
        } else {
            return false;
        }
        true
    }

    fn update_plot(&self, frame: &ChartFrame, state: &mut ChartState, action: &Action) -> bool {
        let domain_value = || {
            frame
                .range
                .and_then(|axis| axis.value(frame.plot, action.position))
        };
        match action.kind {
            ActionKind::Gesture
                if action
                    .gesture
                    .is_some_and(|event| event.gesture == Gesture::HOVER) =>
            {
                if action
                    .gesture
                    .is_some_and(|event| event.phase == GesturePhase::Ended)
                {
                    state.hovered = None;
                } else {
                    state.hovered = frame.hit_test(action.position).map(|mark| mark.id);
                }
            }
            ActionKind::Press => {
                let id = frame.hit_test(action.position).map(|mark| mark.id);
                state.selected = id.filter(|&id| Some(id) != state.selected);
            }
            ActionKind::PanStart if self.brush => {
                state.selection = None;
                state.drag_origin = domain_value();
                state.drag_now = state.drag_origin;
                state.hovered = None;
            }
            ActionKind::PanMove if self.brush => {
                state.drag_now = domain_value();
            }
            ActionKind::PanEnd if self.brush => {
                state.drag_now = domain_value();
                state.selection = state.brush_preview();
                state.drag_origin = None;
                state.drag_now = None;
            }
            ActionKind::Cancel => {
                state.drag_origin = None;
                state.drag_now = None;
            }
            ActionKind::Key => return keyboard(frame, state, &action.value),
            _ => return false,
        }
        true
    }

    fn control_id(&self, group: u64, id: u64) -> u64 {
        (self.key.rotate_left(23)
            ^ id.wrapping_mul(0x517c_c1b7_2722_0a95)
            ^ group.wrapping_mul(0x9e37_79b9_7f4a_7c15))
            | (1 << 63)
    }

    fn button(&self, id: u64, title: &str, enabled: bool) -> Node {
        Button::new(self.control_id(2, id), self.action, title)
            .enabled(enabled)
            .size(ButtonSize::S)
            .into()
    }

    fn table(&self, state: &ChartState) -> Node {
        const PAGE: usize = 20;
        let rows = self.data();
        let pages = rows.len().div_ceil(PAGE).max(1);
        let page = state.page.min(pages - 1);
        let row = |values: [&str; 4], header| {
            Node::grid()
                .columns([Track::Fr(1.), Track::Fr(1.2), Track::Fr(1.), Track::Fr(1.4)])
                .gap(4.0)
                .padding(4.0)
                .semantic(Semantic::TableRow)
                .children(values.map(|text| {
                    Node::label()
                        .text(text)
                        .font_size(12.0)
                        .bold(header)
                        .wrap(true)
                        .semantic(if header {
                            Semantic::ColumnHeader(None)
                        } else {
                            Semantic::TableCell
                        })
                }))
        };
        let table = Node::view()
            .semantic(Semantic::Table)
            .accessible_name(&self.title)
            .child(
                Node::view()
                    .semantic(Semantic::TableHeader)
                    .child(row(["Series", "Label", "Value", "Details"], true)),
            )
            .child(Node::view().semantic(Semantic::TableBody).children(
                rows.iter().skip(page * PAGE).take(PAGE).map(|values| {
                    row(
                        [
                            &values.series,
                            &values.label,
                            &values.value,
                            &values.details,
                        ],
                        false,
                    )
                }),
            ));
        Node::view().gap(6.0).child(table).child(
            Node::row().gap(6.0).align(Align::Center).children([
                self.button(4, "Previous", page > 0),
                Node::label()
                    .text(format!("{} / {}", page + 1, pages))
                    .font_size(12.0),
                self.button(5, "Next", page + 1 < pages),
            ]),
        )
    }
}

fn keyboard(frame: &ChartFrame, state: &mut ChartState, key: &str) -> bool {
    let position = state
        .selected
        .and_then(|id| frame.marks().position(|mark| mark.id == id));
    let len = frame.marks().len();
    let index: usize = match key {
        "Escape" => {
            state.selected = None;
            state.hovered = None;
            state.selection = None;
            return true;
        }
        "Home" => 0,
        "End" => len.saturating_sub(1),
        "ArrowLeft" | "ArrowUp" => {
            position.map_or(len.saturating_sub(1), |index| index.saturating_sub(1))
        }
        "ArrowRight" | "ArrowDown" => {
            position.map_or(0, |index| (index + 1).min(len.saturating_sub(1)))
        }
        "Enter" | " " => position.unwrap_or(0),
        _ => return false,
    };
    state.hovered = None;
    state.selected = frame.marks().nth(index).map(|mark| mark.id);
    true
}
