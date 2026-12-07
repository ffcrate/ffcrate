//! Bounded, local render diagnostics for debug builds.

use alloc::{
    borrow::Cow,
    collections::{BTreeMap, VecDeque},
    format,
    string::String,
    vec::Vec,
};
use core::{
    fmt::{self, Write},
    hash::Hasher,
};

use crate::{
    ActionKind, Align, Axis, ColorRole, Distribution, Drawing, Edges, Graphic, Model, Node,
    NodeKind, Point, Semantic, Size, Theme,
};
use ColorRole::{Background, Danger, Focus, Secondary, Selection, Surface, Text};

mod appearance;
mod frames;
pub use frames::FrameCounter;
mod developer;
pub mod diagnostics;
pub use developer::{
    CLOSE_DEV_MENU, CLOSE_INSPECTOR, DeveloperMode, PICK_ELEMENT, PICK_FROM_INSPECTOR,
    TOGGLE_DEV_MENU, TOGGLE_INSPECTOR_WINDOW,
};
mod trace;
pub use trace::TracePhase;
#[cfg(feature = "agent")]
pub(crate) mod agent;
#[cfg(feature = "desktop")]
mod threads;
#[cfg(feature = "desktop")]
pub use threads::{ThreadMonitor, ThreadProbe};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ViewSource {
    pub(crate) file: Cow<'static, str>,
    pub(crate) line: u32,
    pub(crate) column: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct Component {
    pub(crate) key: Option<u64>,
    pub(crate) name: String,
    pub(crate) values: Vec<Value>,
    pub(crate) evaluated: bool,
}

impl Component {
    #[track_caller]
    pub(crate) fn new(key: Option<u64>, name: &str) -> Self {
        let mut component = Self {
            key,
            name: name.into(),
            values: Vec::new(),
            evaluated: true,
        };
        component.set_source(core::panic::Location::caller());
        component
    }

    pub(crate) fn set_source(&mut self, source: &core::panic::Location<'_>) {
        let value = Value::new(
            "Source",
            "Location",
            &format!("{}:{}:{}", source.file(), source.line(), source.column()),
        );
        if let Some(previous) = self
            .values
            .iter_mut()
            .find(|value| value.kind == "Location")
        {
            *previous = value;
        } else {
            self.values.push(value);
        }
    }
}

pub(crate) fn reuse_components(node: &mut Node) {
    for component in &mut node.components {
        component.evaluated = false;
    }
    for child in &mut node.children {
        reuse_components(child);
    }
}

pub(crate) fn type_label<T: ?Sized>() -> Option<&'static str> {
    let name = core::any::type_name::<T>().split('<').next()?;
    let name = name.rsplit("::").next()?;
    name.chars()
        .all(|c| c.is_alphanumeric() || c == '_')
        .then_some(name)
}

impl PartialEq for Component {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key && self.name == other.name
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Value {
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) value: String,
    pub(crate) slot: Option<(String, String)>,
}

impl Value {
    pub(crate) fn new(name: &str, kind: &str, value: &str) -> Self {
        Self {
            name: name.chars().take(96).collect(),
            kind: kind.into(),
            value: preview(value),
            slot: None,
        }
    }
}

const LIMIT: usize = 2048;
const HISTORY: usize = 64;
const MAX_EDIT_BYTES: usize = 4096;
pub const TOGGLE: u64 = 0xffff_ff00_0000_0001;
/// Show or hide the performance window independently of the inspector.
pub const TOGGLE_PERFORMANCE: u64 = TOGGLE + 11;
pub(crate) const NEXT_PERFORMANCE_THREAD: u64 = TOGGLE + 12;
pub(crate) const PERFORMANCE_WIDTH: f32 = 200.0;
pub(crate) const PERFORMANCE_HEIGHT: f32 = 48.0;
pub(crate) const PERFORMANCE_DETAIL_WIDTH: f32 = 356.0;
pub(crate) const PERFORMANCE_DETAIL_HEIGHT: f32 = 390.0;
pub(crate) const EXPAND_PERFORMANCE: u64 = TOGGLE + 13;
const PERFORMANCE_OVERVIEW: u64 = TOGGLE + 14;
const PERFORMANCE_THREADS: u64 = TOGGLE + 15;
const PERFORMANCE_RECORD: u64 = TOGGLE + 16;
const RECORD_TRACE: u64 = TOGGLE + 17;
/// Copy the most recently completed debug trace to the host clipboard.
pub const COPY_PERFORMANCE_TRACE: u64 = TOGGLE + 18;
#[cfg(feature = "agent")]
/// Copy the selected component's debug context as JSON.
pub const COPY_ELEMENT_CONTEXT: u64 = TOGGLE + 27;
pub const COPY_ELEMENT_REFERENCE: u64 = TOGGLE + 28;
#[cfg(feature = "desktop")]
pub(crate) const SAVE_PERFORMANCE_TRACE: u64 = TOGGLE + 19;
const PERFORMANCE_BODY: u64 = TOGGLE + 40;
const PERFORMANCE_SCROLL: u64 = TOGGLE + 36;
const PERFORMANCE_TILE: f32 = 40.0;
const TREE: u64 = TOGGLE + 1;
const PROFILE: u64 = TOGGLE + 2;
const METRICS: u64 = TOGGLE + 3;
const PAUSE: u64 = TOGGLE + 4;
const CLEAR: u64 = TOGGLE + 5;
const MODEL: u64 = TOGGLE + 6;
const EDIT_INPUT: u64 = TOGGLE + 7;
const EDIT_APPLY: u64 = TOGGLE + 8;
const EDIT_CANCEL: u64 = TOGGLE + 9;
const SHOW_VIEWS: u64 = TOGGLE + 10;
const TREE_SCROLL: u64 = TOGGLE + 32;
const TREE_ROW_HEIGHT: f32 = 26.0;
const TREE_ROW_GAP: f32 = 2.0;
const STATE_SCROLL: u64 = TOGGLE + 33;
const PROFILE_SCROLL: u64 = TOGGLE + 34;
const METRICS_SCROLL: u64 = TOGGLE + 35;
const VIEW_ROW: u64 = TOGGLE + 0x1000;
const WINDOW_ROW: u64 = TOGGLE + 0x2000;
const EDIT_ROW: u64 = TOGGLE + 0x3000;
const STYLE_ROW: u64 = TOGGLE + 0x3200;
const RESET_STYLE: u64 = TOGGLE + 0x3210;

struct Row {
    name: String,
    detail: String,
    identity: String,
    position: String,
    dom_id: String,
    #[cfg(feature = "desktop")]
    native_key: u64,
    fingerprint: u64,
    depth: usize,
    component_depth: Option<usize>,
    control: bool,
    values: Vec<Value>,
    appearance: appearance::Snapshot,
    #[cfg(feature = "agent")]
    global: Option<crate::GlobalId>,
}

/// The mounted element behind a row in the component tree.
pub struct Highlight<'a> {
    pub window: u64,
    pub dom_id: &'a str,
    pub name: &'a str,
    #[cfg(feature = "desktop")]
    pub(crate) native_key: u64,
}

struct Editor {
    name: String,
    slot: String,
    schema: Option<String>,
    draft: String,
    error: Option<&'static str>,
    appearance: Option<(appearance::Target, appearance::Field, String)>,
}

struct Tree {
    route: String,
    theme: Theme,
    rows: Vec<Row>,
    model: BTreeMap<String, (String, bool)>,
    mounted: usize,
    drawn: usize,
    #[cfg(feature = "web")]
    dom_mounted: Option<usize>,
    evaluated: usize,
    #[cfg(any(feature = "desktop", feature = "web"))]
    duplicate: Option<(NodeKind, u64)>,
}

impl Tree {
    fn control_at<'a>(&'a self, row: &'a Row) -> &'a Row {
        if row.control {
            return row;
        }
        self.rows
            .iter()
            .rev()
            .find(|parent| {
                parent.control
                    && row
                        .position
                        .strip_prefix(&parent.position)
                        .is_some_and(|tail| tail.starts_with('.'))
            })
            .unwrap_or(row)
    }

    fn total_views(&self) -> usize {
        #[cfg(feature = "web")]
        if let Some(total) = self.dom_mounted {
            return total;
        }
        self.mounted
    }

    fn view_ratio(&self) -> String {
        format!("{}/{}", self.drawn, self.total_views())
    }

    fn uses_dom(&self) -> bool {
        #[cfg(feature = "web")]
        if self.dom_mounted.is_some() {
            return true;
        }
        false
    }
}

struct Commit {
    window: u64,
    time: f64,
    cost: f64,
    summary: String,
    changes: Vec<String>,
}

struct Lane {
    history: Vec<u16>,
    finished: bool,
}

#[derive(Default)]
pub struct Inspector {
    trees: BTreeMap<u64, Tree>,
    lanes: BTreeMap<String, Lane>,
    commits: VecDeque<Commit>,
    memory: Option<(usize, &'static str)>,
    memory_capacity: Option<usize>,
    selected_window: Option<u64>,
    selected: Option<String>,
    #[cfg(feature = "desktop")]
    hovered: Option<String>,
    show_views: bool,
    show_model: bool,
    editor: Option<Editor>,
    overrides: appearance::Overrides,
    section: u8,
    paused: bool,
    performance_visible: bool,
    performance_thread: usize,
    performance_expanded: bool,
    performance_page: u64,
    trace: trace::Trace,
    trace_notice: Option<String>,
    developer: developer::DeveloperMenu,
    diagnostics: diagnostics::Log,
}

impl Inspector {
    /// Keep view counts current without collecting component props or hook values.
    #[cfg(any(feature = "desktop", feature = "web"))]
    pub(crate) fn observe_tree(&mut self, window: u64, route: &str, root: &Node, now: f64) {
        fn count(node: &Node, duplicate: &mut Option<(NodeKind, u64)>) -> (usize, usize) {
            if duplicate.is_none() && node.children.len() > 1 {
                let mut keys = node
                    .children
                    .iter()
                    .map(|child| child.key)
                    .filter(|key| *key != 0);
                if let Some(first) = keys.next()
                    && let Some(second) = keys.next()
                {
                    let repeated = if first == second {
                        Some(first)
                    } else {
                        let mut seen = alloc::collections::BTreeSet::from([first, second]);
                        keys.find(|key| !seen.insert(*key))
                    };
                    *duplicate = repeated.map(|key| (node.kind, key));
                }
            }
            node.children
                .iter()
                .map(|child| count(child, duplicate))
                .fold(
                    (
                        1,
                        node.components.iter().filter(|item| item.evaluated).count(),
                    ),
                    |(views, components), (child_views, child_components)| {
                        (views + child_views, components + child_components)
                    },
                )
        }
        let mut duplicate = None;
        let (mounted, evaluated) = count(root, &mut duplicate);
        let tree = self.trees.entry(window).or_insert_with(|| Tree {
            route: route.into(),
            theme: Theme::default(),
            rows: Vec::new(),
            model: BTreeMap::new(),
            mounted: 0,
            drawn: 0,
            #[cfg(feature = "web")]
            dom_mounted: None,
            evaluated: 0,
            duplicate: None,
        });
        if let Some((parent, key)) = duplicate
            && (tree.duplicate != duplicate || tree.route != route)
        {
            self.diagnostics.issue(
                diagnostics::Kind::DuplicateKey, "View tree", route, now,
                &format!("Two children of {parent:?} use key {key}. Give each sibling a stable, distinct key."), None,
            );
        }
        tree.duplicate = duplicate;
        if tree.route != route {
            tree.route.clear();
            tree.route.push_str(route);
        }
        tree.theme = root.style.theme.unwrap_or_default();
        tree.mounted = mounted;
        tree.evaluated = evaluated;
    }

    /// Observe a completed Rust view evaluation. Changes compare each node's own properties.
    pub fn capture(
        &mut self,
        window: u64,
        route: &str,
        root: &Node,
        model: &Model,
        time_ms: f64,
        cost_ms: f64,
    ) {
        let before = self.trees.get(&window);
        let mut tree = Tree {
            route: route.into(),
            theme: root.style.theme.unwrap_or_default(),
            rows: Vec::new(),
            model: model
                .0
                .iter()
                .filter(|(key, _)| !key.starts_with("hooks:"))
                .take(256)
                .map(|(key, value)| (key.clone(), (preview(value), fits_editor(value))))
                .collect(),
            mounted: 0,
            drawn: before.map_or(0, |tree| tree.drawn),
            #[cfg(feature = "web")]
            dom_mounted: before.and_then(|tree| tree.dom_mounted),
            evaluated: 0,
            #[cfg(any(feature = "desktop", feature = "web"))]
            duplicate: before
                .filter(|tree| tree.route == route)
                .and_then(|tree| tree.duplicate),
        };
        visit(root, "r".into(), "r".into(), 1, (0, 0), &mut tree);
        if self.window() == Some(window)
            && self
                .selected
                .as_ref()
                .is_some_and(|selected| !tree.rows.iter().any(|row| &row.identity == selected))
        {
            self.selected = None;
            self.editor = None;
        }
        if !self.paused {
            let (summary, changes) = compare(before, &tree);
            if self.commits.len() == HISTORY {
                self.commits.pop_front();
            }
            self.commits.push_back(Commit {
                window,
                time: time_ms,
                cost: cost_ms,
                summary,
                changes,
            });
        }
        self.trees.insert(window, tree);
    }

    pub fn remove_window(&mut self, window: u64) {
        self.overrides.remove_window(window);
        self.dismiss_dev_menu(window);
        if self.window() == Some(window) {
            self.selected_window = None;
            self.selected = None;
            self.editor = None;
            #[cfg(feature = "desktop")]
            self.hover(None);
        }
        self.trees.remove(&window);
    }

    pub fn presented(&mut self, window: u64, drawn: usize) {
        if let Some(tree) = self.trees.get_mut(&window) {
            tree.drawn = drawn;
        }
    }

    #[cfg(feature = "web")]
    pub(crate) fn presented_dom(&mut self, window: u64, mounted: usize) {
        if let Some(tree) = self.trees.get_mut(&window) {
            tree.drawn = mounted;
            tree.dom_mounted = Some(mounted);
        }
    }

    pub fn memory(&mut self, bytes: Option<usize>, label: &'static str) {
        self.memory = bytes.map(|bytes| (bytes, label));
    }

    pub fn memory_capacity(&mut self, bytes: usize) {
        self.memory_capacity = Some(bytes);
    }

    pub fn observe_duration(&mut self, phase: TracePhase, window: u64, at: f64, cost: f64) {
        self.trace.observe(phase, window, at, cost);
        let route = self
            .trees
            .get(&window)
            .map_or("", |tree| tree.route.as_str());
        self.diagnostics.phase(phase, route, at, cost);
    }

    pub fn observe_ui_callback(&mut self, now: f64) {
        self.trace.callback(now);
        let route = self
            .window()
            .and_then(|id| self.trees.get(&id))
            .map_or("", |tree| tree.route.as_str());
        self.diagnostics.callback("UI", route, now);
    }

    pub fn reset_ui_callbacks(&mut self) {
        self.trace.reset_callback();
        self.diagnostics.reset_callbacks();
    }

    pub fn diagnostics(&self) -> &diagnostics::Log {
        &self.diagnostics
    }

    pub fn diagnostics_mut(&mut self) -> &mut diagnostics::Log {
        &mut self.diagnostics
    }

    pub fn report_diagnostic(&mut self, window: u64, now: f64, report: diagnostics::Report) {
        let route = self
            .trees
            .get(&window)
            .map_or("", |tree| tree.route.as_str());
        self.diagnostics.report("UI", route, now, report);
    }

    pub fn report_issue(
        &mut self,
        window: u64,
        now: f64,
        kind: diagnostics::Kind,
        lane: &str,
        report: diagnostics::Report,
    ) {
        let route = self
            .trees
            .get(&window)
            .map_or("", |tree| tree.route.as_str());
        self.diagnostics
            .issue(kind, lane, route, now, &report.message, report.source);
    }

    #[cfg(feature = "web")]
    pub fn report_scene_diagnostic(&mut self, window: u64, report: diagnostics::Report) {
        self.report_diagnostic(window, self.trace.now(), report);
    }

    #[cfg(feature = "web")]
    pub fn report_worklet_failure(&mut self, window: u64, lane: u64, message: &str) {
        self.report_issue(
            window,
            self.trace.now(),
            diagnostics::Kind::WorkletFailure,
            &format!("Worklet #{lane}"),
            diagnostics::Report {
                error: true,
                message: message.into(),
                source: None,
            },
        );
    }

    pub fn sample_counters(&mut self, now: f64) {
        self.trace.clock(now);
        if self.trace.counters_due() {
            self.trace.counters(trace::Counters {
                memory: self.memory.map(|(bytes, _)| bytes),
                capacity: self.memory_capacity,
                views: self.tree().map(|tree| (tree.drawn, tree.total_views())),
                threads: self
                    .lanes
                    .iter()
                    .filter_map(|(name, lane)| Some((name.clone(), *lane.history.last()?)))
                    .collect(),
            });
        }
    }

    pub fn recording_performance(&self) -> bool {
        self.trace.recording()
    }

    pub fn performance_report(&self) -> Option<String> {
        self.trace.report()
    }

    /// Handle controls common to the overlay and the full inspector.
    pub fn performance_action(&mut self, action: u64, now: f64) -> bool {
        match action {
            TOGGLE_PERFORMANCE => self.performance_visible = !self.performance_visible,
            EXPAND_PERFORMANCE => self.performance_expanded = !self.performance_expanded,
            PERFORMANCE_OVERVIEW | PERFORMANCE_THREADS | PERFORMANCE_RECORD => {
                self.performance_page = action
            }
            RECORD_TRACE => {
                self.trace_notice = None;
                self.trace.toggle(now);
            }
            NEXT_PERFORMANCE_THREAD => {
                let threads = self
                    .lanes
                    .keys()
                    .filter(|name| !name.starts_with("UI ·"))
                    .count();
                self.performance_thread = (self.performance_thread + 1) % threads.max(1);
            }
            _ => return false,
        }
        true
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn trace_notice(&mut self, message: String) {
        self.trace_notice = Some(message);
    }

    pub fn thread_rate(&mut self, name: &str, counter: &FrameCounter, now_ms: u64, finished: bool) {
        self.lanes.insert(
            name.into(),
            Lane {
                history: counter.history(now_ms),
                finished,
            },
        );
    }

    pub fn remove_lane(&mut self, name: &str) {
        self.lanes.remove(name);
    }

    fn tree(&self) -> Option<&Tree> {
        self.window().and_then(|id| self.trees.get(&id))
    }

    pub(crate) fn window(&self) -> Option<u64> {
        self.selected_window
            .or_else(|| self.trees.keys().next().copied())
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn select_window(&mut self, window: u64) {
        if self.trees.contains_key(&window) && self.window() != Some(window) {
            self.selected_window = Some(window);
            self.selected = None;
            self.editor = None;
            self.hover(None);
        }
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn is_panel_action(id: u64) -> bool {
        (TOGGLE..TOGGLE + 0x4000).contains(&id)
    }

    fn picked<'a>(&self, tree: &'a Tree) -> Option<&'a Row> {
        let identity = self.selected.as_deref()?;
        tree.rows.iter().find(|row| row.identity == identity)
    }

    /// Copyable locator for the selected element. The reference omits view and model values.
    pub fn element_reference(&self) -> Option<String> {
        let window = self.window()?;
        let tree = self.tree()?;
        let row = self.picked(tree)?;
        let source = row_source(row).or_else(|| {
            tree.rows
                .iter()
                .rev()
                .filter(|parent| {
                    row.position == parent.position
                        || row
                            .position
                            .strip_prefix(&parent.position)
                            .is_some_and(|tail| tail.starts_with('.'))
                })
                .find_map(row_source)
        });
        #[cfg(feature = "desktop")]
        let selector_id = format!("{}", row.native_key);
        #[cfg(not(feature = "desktop"))]
        let selector_id = row.dom_id.clone();
        Some(format!(
            "{{\"schema\":\"ffcrate.element/1\",\"route\":{},\"window\":\"{window}\",\"selector\":{{\"id\":{}}},\"identity\":{},\"path\":{},\"kind\":{},\"action\":{},\"source\":{}}}",
            quote(&tree.route),
            quote(&selector_id),
            quote(&row.identity),
            quote(&row.position),
            quote(&row.name),
            row.values
                .iter()
                .find(|value| value.name == "Action")
                .map_or("null", |value| value.value.as_str()),
            source.as_deref().unwrap_or("null"),
        ))
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn reveal_selected(&self, ui: &mut crate::Ui) {
        let Some(tree) = self.tree() else { return };
        let Some(row) = self.picked(tree) else { return };
        if let Some(index) = tree.rows.iter().position(|item| core::ptr::eq(row, item)) {
            ui.reveal_inspected_row(
                TREE_SCROLL,
                index as f32 * (TREE_ROW_HEIGHT + TREE_ROW_GAP),
                TREE_ROW_HEIGHT,
            );
        }
    }

    fn row_for_action(&self, action: u64) -> Option<&Row> {
        let index = action.checked_sub(VIEW_ROW)?;
        self.tree()?.rows.get(usize::try_from(index).ok()?)
    }

    fn target<'a>(&self, row: &'a Row) -> Option<Highlight<'a>> {
        Some(Highlight {
            window: self.window()?,
            dom_id: &row.dom_id,
            name: &row.name,
            #[cfg(feature = "desktop")]
            native_key: row.native_key,
        })
    }

    pub fn highlight_row(&self, action: u64) -> Option<Highlight<'_>> {
        if self.section != 0 {
            return None;
        }
        self.target(self.row_for_action(action)?)
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn hover(&mut self, action: Option<u64>) -> bool {
        let target = action
            .filter(|_| self.section == 0)
            .and_then(|action| self.row_for_action(action))
            .map(|row| row.identity.clone());
        if target == self.hovered {
            return false;
        }
        self.hovered = target;
        true
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn highlight(&self) -> Option<Highlight<'_>> {
        if self.section != 0 {
            return None;
        }
        let identity = self.hovered.as_deref().or(self.selected.as_deref())?;
        self.target(
            self.tree()?
                .rows
                .iter()
                .find(|row| row.identity == identity)?,
        )
    }

    /// Handle a local inspector input and return the affected window when application state changes.
    pub fn action(
        &mut self,
        action: u64,
        kind: ActionKind,
        value: &str,
        model: &mut Model,
    ) -> Option<u64> {
        if kind == ActionKind::Change && action == EDIT_INPUT {
            if let Some(editor) = &mut self.editor {
                editor.draft.clear();
                editor.draft.extend(value.chars().take(MAX_EDIT_BYTES + 1));
                editor.error = None;
            }
            return None;
        }
        if (kind == ActionKind::Press && action == EDIT_APPLY)
            || (kind == ActionKind::Submit && action == EDIT_INPUT)
        {
            return self.apply_edit(model);
        }
        if kind != ActionKind::Press {
            return None;
        }
        match action {
            TREE => self.section = 0,
            PROFILE => self.section = 1,
            METRICS => self.section = 2,
            TOGGLE_PERFORMANCE | NEXT_PERFORMANCE_THREAD => {
                self.performance_action(action, 0.0);
            }
            PAUSE => self.paused = !self.paused,
            CLEAR => self.commits.clear(),
            MODEL => {
                self.show_model = true;
                self.selected = None;
                self.editor = None;
            }
            EDIT_CANCEL => self.editor = None,
            RESET_STYLE => {
                let window = self.window()?;
                let tree = self.tree()?;
                let target = self.picked(tree)?.appearance.target?;
                let route = tree.route.clone();
                self.overrides.remove(window, &route, target);
                self.editor = None;
                return Some(window);
            }
            SHOW_VIEWS => {
                self.show_views = !self.show_views;
                if !self.show_views
                    && self
                        .tree()
                        .and_then(|tree| self.picked(tree))
                        .is_some_and(|row| row.component_depth.is_none())
                {
                    self.selected = None;
                    self.editor = None;
                }
            }
            id if (VIEW_ROW..VIEW_ROW + LIMIT as u64).contains(&id) => {
                self.selected = self.row_for_action(id).map(|row| row.identity.clone());
                self.show_model = false;
                self.editor = None;
            }
            id if (WINDOW_ROW..EDIT_ROW).contains(&id) => {
                self.selected_window = self.trees.keys().nth((id - WINDOW_ROW) as usize).copied();
                self.selected = None;
                self.editor = None;
                #[cfg(feature = "desktop")]
                self.hover(None);
            }
            id if (EDIT_ROW..EDIT_ROW + 256).contains(&id) => {
                self.editor = self.edit_field((id - EDIT_ROW) as usize, model);
            }
            id if (STYLE_ROW..STYLE_ROW + appearance::Field::ALL.len() as u64).contains(&id) => {
                self.editor = (|| {
                    let tree = self.tree()?;
                    let snapshot = self.picked(tree)?.appearance;
                    let field = appearance::Field::ALL[(id - STYLE_ROW) as usize];
                    Some(Editor {
                        name: field.label().into(),
                        slot: String::new(),
                        schema: None,
                        draft: snapshot.value(field),
                        error: None,
                        appearance: Some((snapshot.target?, field, tree.route.clone())),
                    })
                })();
            }
            _ => {}
        }
        None
    }

    fn edit_field(&self, index: usize, model: &Model) -> Option<Editor> {
        let tree = self.tree()?;
        let (name, slot, schema, draft) = if self.show_model {
            let key = tree.model.keys().nth(index)?;
            (key.clone(), key.clone(), None, model.get(key).into())
        } else {
            let entry = self.picked(tree)?.values.get(index)?;
            let (slot, schema) = entry.slot.as_ref()?;
            (
                entry.name.clone(),
                slot.clone(),
                Some(schema.clone()),
                entry.value.clone(),
            )
        };
        fits_editor(&draft).then_some(Editor {
            name,
            slot,
            schema,
            draft,
            error: None,
            appearance: None,
        })
    }

    fn apply_edit(&mut self, model: &mut Model) -> Option<u64> {
        let window = self.window()?;
        if let Some(editor) = &self.editor
            && let Some((target, field, route)) = &editor.appearance
        {
            let valid = self.tree().is_some_and(|tree| {
                tree.route == *route
                    && self
                        .picked(tree)
                        .is_some_and(|row| row.appearance.target == Some(*target))
            });
            if !valid {
                self.editor = None;
                return None;
            }
            return match self
                .overrides
                .set(window, route, *target, *field, &editor.draft)
            {
                Ok(()) => {
                    self.editor = None;
                    Some(window)
                }
                Err(error) => {
                    self.editor.as_mut().expect("style editor").error = Some(error);
                    None
                }
            };
        }
        if let Some(editor) = &self.editor
            && let Some(schema) = &editor.schema
            && !self
                .tree()
                .and_then(|tree| self.picked(tree))
                .is_some_and(|row| {
                    row.values.iter().any(|value| {
                        value
                            .slot
                            .as_ref()
                            .is_some_and(|(key, kind)| key == &editor.slot && kind == schema)
                    })
                })
        {
            self.editor = None;
            return None;
        }
        let editor = self.editor.as_mut()?;
        if !fits_editor(&editor.draft) {
            editor.error = Some("Enter at most 4 KiB of text.");
            return None;
        }
        let value = if let Some(schema) = &editor.schema {
            let Some(value) = crate::hooks::decode_debug_edit(schema, &editor.draft) else {
                editor.error = Some("The value does not match the Rust type.");
                return None;
            };
            format!("{schema}\0{value}")
        } else {
            editor.draft.clone()
        };
        model.set(&editor.slot, value);
        self.editor = None;
        Some(window)
    }

    #[cfg(any(feature = "desktop", feature = "web"))]
    pub(crate) fn styled(&self, window: u64, route: &str, root: Node) -> Node {
        self.overrides.style(window, route, root)
    }

    pub fn panel(&self) -> Node {
        self.window_panel(false)
    }

    /// Render the same inspector in a host panel or a separate window.
    pub fn window_panel(&self, detached: bool) -> Node {
        self.panel_layout(false, detached)
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn native_panel(&self, detached: bool) -> Node {
        self.panel_layout(
            cfg!(any(target_os = "ios", target_os = "android")),
            detached,
        )
    }

    fn panel_layout(&self, stacked: bool, detached: bool) -> Node {
        let tree = self.tree();
        let mut memory = self.memory.map_or_else(
            || "Memory unavailable".into(),
            |(bytes, label)| format!("{label} {:.1} MiB", bytes as f64 / 1_048_576.0),
        );
        if let Some(bytes) = self.memory_capacity {
            write!(memory, " / {:.1} MiB capacity", bytes as f64 / 1_048_576.0).unwrap();
        }
        let views = tree.map_or_else(
            || "No application window".into(),
            |tree| {
                format!(
                    "{} views · {} presented · {} component evaluations",
                    tree.mounted, tree.drawn, tree.evaluated
                )
            },
        );
        let placement = if detached {
            "Show in app"
        } else {
            "Open in window"
        };
        let info = format!("{memory}   ·   {views}");
        let header = crate::view! {
            <View semantic={Semantic::Header} class="gap-1.5">
                <Row class="items-center gap-1.5 flex-wrap">
                    <Heading level=2 class="flex-1 text-primary font-bold" font_size={21.0} text="FFCrate DevTools"/>
                    {developer::control(TOGGLE_INSPECTOR_WINDOW, placement)}
                    {developer::control(CLOSE_INSPECTOR, "Close")}
                </Row>
                <Text class="text-secondary text-xs" text={info} wrap={true}/>
            </View>
        };
        let body = match self.section {
            1 => self.profile(),
            2 => self.metrics(),
            _ => self.elements(stacked),
        };
        Node::column()
            .theme(tree.map_or_else(Theme::default, |tree| tree.theme))
            .background_role(Background)
            .padding(16.0)
            .gap(12.0)
            .child(header)
            .child(
                Node::row()
                    .flex_wrap(crate::FlexWrap::Wrap)
                    .gap(6.0)
                    .children([
                        tab(TREE, "Components", self.section == 0),
                        tab(PROFILE, "Profiler", self.section == 1),
                        tab(METRICS, "Threads & FPS", self.section == 2),
                        tab(
                            TOGGLE_PERFORMANCE,
                            if self.performance_visible {
                                "Hide overlay"
                            } else {
                                "Show overlay"
                            },
                            self.performance_visible,
                        ),
                    ]),
            )
            .child(body)
    }

    pub fn performance_visible(&self) -> bool {
        self.performance_visible
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn performance_expanded(&self) -> bool {
        self.performance_expanded
    }

    /// Compact summary for an app window. The inspector can remain closed while it is shown.
    pub fn performance_panel(&self, window: Option<u64>) -> Node {
        let tree = window
            .and_then(|id| self.trees.get(&id))
            .or_else(|| self.tree());
        let theme = tree.map_or_else(Theme::default, |tree| tree.theme);
        let ui = self.lanes.iter().find(|(name, _)| name.starts_with("UI ·"));
        let background = || {
            self.lanes
                .iter()
                .filter(|(name, _)| !name.starts_with("UI ·"))
        };
        let count = background().count();
        let memory = self.memory.map_or_else(
            || "—".into(),
            |(bytes, _)| format!("{:.1}MiB", bytes as f64 / 1_048_576.0),
        );
        let views = tree.map_or_else(|| "—".into(), Tree::view_ratio);
        let tiles = Node::row()
            .height(PERFORMANCE_HEIGHT)
            .padding(4.0)
            .gap(4.0)
            .align_items(Align::Center)
            .children([
                performance_stat("RAM", memory),
                performance_stat("Views", views),
                performance_lane("UI", ui, theme),
                performance_lane(
                    "BG",
                    background().nth(self.performance_thread % count.max(1)),
                    theme,
                ),
            ]);
        let expanded = self.performance_expanded;
        let details = if expanded {
            let page = match self.performance_page {
                PERFORMANCE_THREADS | PERFORMANCE_RECORD => self.performance_page,
                _ => PERFORMANCE_OVERVIEW,
            };
            let body = match page {
                PERFORMANCE_THREADS => self.thread_rows(),
                PERFORMANCE_RECORD => self.recorder(),
                _ => self.performance_overview(tree),
            };
            Some(
                Node::column()
                    .key(PERFORMANCE_SCROLL)
                    .padding(8.0)
                    .gap(8.0)
                    .flex(1.0)
                    .semantic(Semantic::DisclosurePanel {
                        trigger: EXPAND_PERFORMANCE,
                    })
                    .child(
                        Node::row()
                            .gap(4.0)
                            .flex_wrap(crate::FlexWrap::Wrap)
                            .children([
                                tab(
                                    PERFORMANCE_OVERVIEW,
                                    "Overview",
                                    page == PERFORMANCE_OVERVIEW,
                                ),
                                tab(PERFORMANCE_THREADS, "Threads", page == PERFORMANCE_THREADS),
                                tab(PERFORMANCE_RECORD, "Trace", page == PERFORMANCE_RECORD),
                                tab(TOGGLE_PERFORMANCE, "Hide", false),
                            ]),
                    )
                    .child(
                        Node::scroll_view()
                            .key(PERFORMANCE_BODY + (page - PERFORMANCE_OVERVIEW))
                            .flex(1.0)
                            .gap(8.0)
                            .child(body),
                    ),
            )
        } else {
            None
        };
        Node::column()
            .width(if expanded {
                PERFORMANCE_DETAIL_WIDTH
            } else {
                PERFORMANCE_WIDTH
            })
            .height(if expanded {
                PERFORMANCE_DETAIL_HEIGHT
            } else {
                PERFORMANCE_HEIGHT
            })
            .theme(theme)
            .accessible_name("Performance overlay")
            .background_role(Background)
            .border_role(if self.trace.recording() {
                Danger
            } else {
                crate::ColorRole::Border
            })
            .radius(6.0)
            .child(
                Node::column()
                    .semantic(Semantic::Header)
                    .height(PERFORMANCE_HEIGHT)
                    .flex_shrink(0.0)
                    .child(
                        Node::pressable()
                            .key(EXPAND_PERFORMANCE)
                            .action(EXPAND_PERFORMANCE)
                            .semantic(Semantic::DisclosureTrigger {
                                panel: PERFORMANCE_SCROLL,
                                open: expanded,
                            })
                            .accessible_name(if expanded {
                                "Collapse performance overlay"
                            } else {
                                "Expand performance overlay"
                            })
                            .height(PERFORMANCE_HEIGHT)
                            .child(tiles.flex(1.0)),
                    ),
            )
            .children(details)
    }

    fn performance_overview(&self, tree: Option<&Tree>) -> Node {
        let views = tree.map_or_else(|| "—".into(), Tree::view_ratio);
        let meaning = if tree.is_some_and(Tree::uses_dom) {
            "Attached / projected DOM elements. The browser paints them outside the Rust renderer."
        } else {
            "Drawn in the last paint / mounted in the scene. Clipped elements can stay mounted."
        };
        let memory = self.memory.map_or_else(
            || "—".into(),
            |(bytes, name)| format!("{name} · {:.1} MiB", bytes as f64 / 1_048_576.0),
        );
        let timing = TracePhase::ALL.into_iter().filter_map(|phase| {
            let (p95, max) = self.trace.timing(phase)?;
            Some(
                label(
                    format!("{} · {:.1} / {:.1} ms", phase.label(), p95, max),
                    Text,
                )
                .wrap(true),
            )
        });
        Node::column()
            .gap(8.0)
            .child(label(format!("Views  {views}"), Text).bold(true))
            .child(label(meaning, Secondary).wrap(true))
            .child(label(memory, Text))
            .children(self.memory_capacity.map(|bytes| {
                label(
                    format!(
                        "Wasm linear memory capacity · {:.1} MiB",
                        bytes as f64 / 1_048_576.0
                    ),
                    Secondary,
                )
                .wrap(true)
            }))
            .child(label("Recent timings · p95 / max", Text).bold(true))
            .children(timing)
            .child(tab(TOGGLE, "Inspect components", false))
    }

    fn recorder(&self) -> Node {
        let recording = self.trace.recording();
        let controls = Node::row()
            .gap(6.0)
            .flex_wrap(crate::FlexWrap::Wrap)
            .children([
                tab(
                    RECORD_TRACE,
                    if recording {
                        "Stop recording"
                    } else {
                        "Start recording"
                    },
                    recording,
                ),
                tab(COPY_PERFORMANCE_TRACE, "Copy trace JSON", false).enabled(self.trace.ready()),
            ]);
        #[cfg(feature = "desktop")]
        let controls = controls.child(
            tab(SAVE_PERFORMANCE_TRACE, "Save trace and copy path", false)
                .enabled(self.trace.ready()),
        );
        Node::column().gap(8.0)
            .child(label(self.trace.status(), if recording { Danger } else { Text }).wrap(true))
            .child(controls)
            .children(self.trace_notice.as_ref().map(|text| label(text, Text).wrap(true)))
            .child(label(
                "The trace includes callback gaps, UI work and sampled counters. Open the copied JSON in a trace viewer.",
                Secondary,
            ).wrap(true))
    }

    fn elements(&self, stacked: bool) -> Node {
        let mut content = Node::column().flex(1.0).gap(7.0);
        if self.trees.len() > 1 {
            content = content.child(
                Node::row()
                    .gap(6.0)
                    .children(
                        self.trees
                            .iter()
                            .enumerate()
                            .map(|(index, (window, tree))| {
                                tab(
                                    WINDOW_ROW + index as u64,
                                    &format!("{window} · {}", tree.route),
                                    self.window() == Some(*window),
                                )
                            }),
                    ),
            );
        }
        let Some(tree) = self.tree() else {
            return content;
        };
        let has_components = tree.rows.iter().any(|row| row.component_depth.is_some());
        let showing_views = self.show_views || !has_components;
        let views = has_components.then(|| tab(SHOW_VIEWS, "Show views", self.show_views));
        let controls = crate::view! {
            <Row class="flex-wrap gap-1.5">
                {developer::control(PICK_FROM_INSPECTOR, "Select an element to inspect")}
                {tab(MODEL, "Model state", self.show_model)}
                {views}
            </Row>
        };
        let list = Node::scroll_view()
            .key(TREE_SCROLL)
            .accessible_name("Component tree")
            .flex(1.0)
            .content_padding(Edges::all(5.0))
            .gap(TREE_ROW_GAP)
            .radius(6.0)
            .background_role(Surface)
            .children(tree.rows.iter().enumerate().filter_map(|(index, row)| {
                let active = self.selected.as_deref() == Some(&row.identity);
                let depth = if showing_views {
                    row.depth
                } else {
                    row.component_depth?
                };
                let text = if row.component_depth.is_some() {
                    row.name.clone()
                } else {
                    format!("{}{}", row.name, row.detail)
                };
                Some(
                    Node::pressable()
                        .key(VIEW_ROW + index as u64)
                        .action(VIEW_ROW + index as u64)
                        .height(TREE_ROW_HEIGHT)
                        .axis(Axis::Horizontal)
                        .align(Align::Center)
                        .padding_xy(7.0, 0.0)
                        .radius(4.0)
                        .selected(active)
                        .background_role(if active { Selection } else { Surface })
                        .classes(crate::classes!("hover:bg-control-hover"))
                        .child(Node::spacer().width(depth.min(10) as f32 * 8.0))
                        .child(
                            label(
                                text,
                                if active || row.component_depth.is_some() {
                                    Text
                                } else {
                                    Secondary
                                },
                            )
                            .flex(1.0),
                        ),
                )
            }));
        let selection = self.picked(tree);
        let mut detail = Node::scroll_view()
            .key(STATE_SCROLL)
            .accessible_name("Selected component details")
            .flex(1.0)
            .content_padding(Edges::all(9.0))
            .gap(8.0)
            .radius(6.0)
            .background_role(Surface);
        if self.show_model {
            detail = detail.child(label("Model state", Focus)).children(
                tree.model
                    .iter()
                    .enumerate()
                    .map(|(index, (key, (value, editable)))| {
                        value_row(key, value, editable.then_some(index))
                    }),
            );
        } else if let Some(row) = selection {
            detail = detail.child(label(format!("{}{}", row.name, row.detail), Focus).wrap(true));
            detail = detail.child(developer::control(
                COPY_ELEMENT_REFERENCE,
                "Copy element reference",
            ));
            if row.values.iter().all(|value| value.kind == "Location") {
                detail = detail.child(label("This component has no hooks.", Secondary).wrap(true));
            }
            detail = detail.children(row.values.iter().enumerate().map(|(index, entry)| {
                let name = if let Some((_, schema)) = &entry.slot {
                    format!("{} · {} ({schema})", entry.kind, entry.name)
                } else if entry.name.is_empty() {
                    entry.kind.clone()
                } else {
                    format!("{} · {}", entry.kind, entry.name)
                };
                value_row(
                    &name,
                    &preview(&entry.value),
                    entry.slot.as_ref().map(|_| index),
                )
            }));
            detail = detail.child(label("Appearance", Focus).bold(true));
            if row.appearance.target.is_some() {
                detail = detail.child(tab(RESET_STYLE, "Reset appearance", false));
            }
            detail = detail.children(appearance::Field::ALL.iter().enumerate().map(
                |(index, &field)| {
                    inspection_row(
                        field.label(),
                        &row.appearance.value(field),
                        row.appearance.target.map(|_| STYLE_ROW + index as u64),
                    )
                },
            ));
        } else {
            detail = detail
                .child(label("Select a component or view to inspect it.", Secondary).wrap(true));
        }
        let detail = Node::column()
            .flex(1.0)
            .gap(6.0)
            .children(self.editor.iter().map(edit_controls))
            .child(detail);
        content.child(controls).child(
            Node::column()
                .axis(if stacked {
                    Axis::Vertical
                } else {
                    Axis::Horizontal
                })
                .accessible_name("Component panes")
                .flex(1.0)
                .gap(10.0)
                .children([
                    Node::column()
                        .gap(6.0)
                        .flex(1.0)
                        .children([label("Component tree", Focus), list]),
                    Node::column()
                        .gap(6.0)
                        .flex(if stacked { 1.5 } else { 1.0 })
                        .children([label("Details", Focus), detail]),
                ]),
        )
    }

    fn profile(&self) -> Node {
        let controls = Node::row().gap(7.0).children([
            tab(
                PAUSE,
                if self.paused {
                    "Resume change log"
                } else {
                    "Pause change log"
                },
                self.paused,
            ),
            tab(CLEAR, "Clear change log", false),
        ]);
        let records = Node::scroll_view()
            .key(PROFILE_SCROLL)
            .height(375.0)
            .gap(7.0)
            .children(self.commits.iter().rev().map(|row| {
                Node::column()
                    .padding(8.0)
                    .gap(5.0)
                    .radius(5.0)
                    .background_role(Surface)
                    .child(label(
                        format!(
                            "{:>8.1} ms · window {} · render {:.2} ms · {}",
                            row.time, row.window, row.cost, row.summary
                        ),
                        Text,
                    ))
                    .children(row.changes.iter().map(|change| label(change, Secondary)))
            }));
        Node::column()
            .gap(8.0)
            .child(self.recorder())
            .child(controls)
            .child(records)
    }

    fn metrics(&self) -> Node {
        Node::scroll_view()
            .key(METRICS_SCROLL)
            .height(400.0)
            .child(self.thread_rows())
    }

    fn thread_rows(&self) -> Node {
        let theme = self.tree().map_or_else(Theme::default, |tree| tree.theme);
        let (ui, background): (Vec<_>, Vec<_>) = self
            .lanes
            .iter()
            .partition(|(name, _)| name.starts_with("UI ·"));
        let next_overlay_thread = self.performance_visible && background.len() > 1;
        let graph = Node::column()
            .accessible_name("Thread graphs")
            .gap(9.0)
            .children(ui.into_iter().chain(background).map(|(name, lane)| {
                let rate = lane
                    .history
                    .last()
                    .map_or_else(|| "—".into(), |rate| format!("{rate}"));
                let bars = Node::from(rate_drawing(
                    &lane.history,
                    Size::new(320.0, 32.0),
                    Focus.resolve(theme),
                ))
                .height(32.0);
                let count = Node::row().align(Align::Center).gap(7.0).children([
                    label(name, Text).flex(1.0).wrap(true),
                    label(
                        if lane.finished {
                            "Finished"
                        } else {
                            "Callbacks/s"
                        },
                        Secondary,
                    ),
                    Node::label()
                        .text(rate)
                        .font_size(19.0)
                        .bold(true)
                        .color_role(Text),
                ]);
                Node::column()
                    .padding(9.0)
                    .radius(6.0)
                    .gap(6.0)
                    .background_role(Surface)
                    .child(count)
                    .child(bars)
            }));
        Node::column()
            .gap(8.0)
            .child(
                label(
                    "UI counts display or event-loop callbacks each second. Background lanes count probes serviced by registered threads.",
                    Secondary,
                )
                .wrap(true),
            )
            .children(
                next_overlay_thread
                    .then(|| tab(NEXT_PERFORMANCE_THREAD, "Next overlay thread", false)),
            )
            .child(graph)
    }
}

fn performance_stat(name: &str, value: String) -> Node {
    Node::column()
        .flex(1.0)
        .align_items(Align::Center)
        .gap(1.0)
        .child(label(name, Secondary).font_size(10.0))
        .child(label(value, Text).font_size(10.0).bold(true))
}

fn performance_lane(name: &str, lane: Option<(&String, &Lane)>, theme: Theme) -> Node {
    let history = lane.map_or(&[][..], |(_, lane)| lane.history.as_slice());
    let value = history
        .last()
        .map_or_else(|| "—".into(), |rate| format!("{rate}"));
    let side = PERFORMANCE_TILE;
    let surface = ColorRole::Field.resolve(theme);
    let paint = surface.mix(Focus.resolve(theme), 0.44);
    Node::stack()
        .width(side)
        .height(side)
        .flex_shrink(0.0)
        .background(surface)
        .accessible_name(lane.map_or(name, |(name, _)| name.as_str()))
        .children(
            (!history.is_empty())
                .then(|| Node::from(rate_drawing(history, Size::new(side, side), paint))),
        )
        .child(
            Node::column()
                .align_items(Align::Center)
                .justify_content(Distribution::Center)
                .child(label(name, Text).font_size(9.0))
                .child(label(value, Text).font_size(14.0).bold(true)),
        )
}

fn rate_drawing(history: &[u16], size: Size, paint: crate::Color) -> Drawing {
    let step = size.width / 36.0;
    let left = step * 36_usize.saturating_sub(history.len()) as f32;
    let ceiling = f32::from(history.iter().copied().max().unwrap_or(0).max(60));
    let points = core::iter::once(Point::new(left, size.height))
        .chain(history.iter().enumerate().flat_map(|(index, &rate)| {
            let x = left + index as f32 * step;
            let y = size.height - (f32::from(rate) / ceiling * (size.height - 2.0)).max(1.0);
            [Point::new(x, y), Point::new(x + step, y)]
        }))
        .chain(core::iter::once(Point::new(size.width, size.height)));
    Drawing::new(size, [Graphic::polygon(points, paint, None)])
}

fn value_row(name: &str, value: &str, edit: Option<usize>) -> Node {
    inspection_row(name, value, edit.map(|index| EDIT_ROW + index as u64))
}

fn inspection_row(name: &str, value: &str, action: Option<u64>) -> Node {
    let mut heading = Node::row()
        .align(Align::Center)
        .gap(5.0)
        .child(label(name, Focus).wrap(true).flex(1.0));
    if let Some(action) = action {
        heading = heading.child(tab(action, "Edit", false).accessible_name(format!("Edit {name}")));
    }
    Node::column()
        .gap(3.0)
        .padding(7.0)
        .radius(5.0)
        .background_role(Background)
        .child(heading)
        .child(label(if value.is_empty() { "(empty)" } else { value }, Text).wrap(true))
}

fn edit_controls(editor: &Editor) -> Node {
    let multiline = editor.appearance.is_none()
        && editor
            .schema
            .as_deref()
            .is_none_or(|schema| schema == "String");
    let field = if multiline {
        Node::text_area().height(60.0)
    } else {
        Node::input().height(32.0)
    };
    let mut form = Node::column()
        .gap(6.0)
        .padding(8.0)
        .radius(5.0)
        .background_role(Background)
        .child(label(format!("Edit {}", editor.name), Focus).wrap(true))
        .child(
            field
                .key(EDIT_INPUT)
                .action(EDIT_INPUT)
                .text(&editor.draft)
                .accessible_name(format!("Value for {}", editor.name))
                .color_role(Text)
                .font_size(13.0)
                .background_role(Surface)
                .padding(6.0)
                .radius(4.0),
        )
        .child(Node::row().gap(6.0).children([
            tab(EDIT_APPLY, "Apply", true),
            tab(EDIT_CANCEL, "Cancel", false),
        ]));
    if let Some(error) = editor.error {
        form = form.child(label(error, Danger).wrap(true));
    } else if let Some((_, field, _)) = editor.appearance {
        form = form.child(label(field.hint(), Secondary).wrap(true));
    }
    form
}

fn tab(key: u64, name: &str, active: bool) -> Node {
    Node::pressable()
        .key(key)
        .action(key)
        .radius(5.0)
        .height(29.0)
        .padding_xy(10.0, 4.0)
        .background_role(if active { Selection } else { Surface })
        .classes(crate::classes!("hover:bg-control-hover"))
        .selected(active)
        .child(label(name, Text))
}

fn label(value: impl Into<String>, color: ColorRole) -> Node {
    Node::label()
        .semantic(Semantic::Paragraph)
        .text(value)
        .color_role(color)
        .font_size(12.0)
}

fn preview(input: &str) -> String {
    input
        .chars()
        .take(512)
        .map(|ch| if ch == '\0' { ' ' } else { ch })
        .collect()
}

fn row_source(row: &Row) -> Option<String> {
    let location = row.values.iter().find(|value| value.kind == "Location")?;
    let mut parts = location.value.rsplitn(3, ':');
    let column: u32 = parts.next()?.parse().ok()?;
    let line: u32 = parts.next()?.parse().ok()?;
    Some(format!(
        "{{\"file\":{},\"line\":{line},\"column\":{column}}}",
        quote(parts.next()?)
    ))
}

pub(crate) fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' | '\\' => {
                out.push('\\');
                out.push(character);
            }
            '\0'..='\u{1f}' => write!(out, "\\u{:04x}", character as u32).unwrap(),
            _ => out.push(character),
        }
    }
    out.push('"');
    out
}

pub(crate) fn fits_editor(value: &str) -> bool {
    value.len() <= MAX_EDIT_BYTES && !value.contains('\0')
}

struct Fingerprint(u64);

impl Hasher for Fingerprint {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3);
        }
    }
}

impl Write for Fingerprint {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.write(text.as_bytes());
        Ok(())
    }
}

fn visit(
    node: &Node,
    path: String,
    dom_path: String,
    native_path: u64,
    (depth, component_depth): (usize, usize),
    tree: &mut Tree,
) {
    tree.mounted += 1;
    tree.evaluated += node
        .components
        .iter()
        .filter(|component| component.evaluated)
        .count();
    let dom_id = node.dom_id(dom_path);
    let native_path = node.global.map_or(native_path, crate::GlobalId::path);
    let native_path = node
        .navigation
        .as_ref()
        .map_or(native_path, crate::render::canvas::screen_path);
    #[cfg(feature = "desktop")]
    let native_key = crate::render::canvas::inspect_key(node, native_path);
    if tree.rows.len() < LIMIT {
        let appearance = appearance::Snapshot::of(node, tree.theme);
        let mut fingerprint = Fingerprint(0xcbf2_9ce4_8422_2325);
        write!(
            fingerprint,
            "{:?}",
            (
                node.kind,
                node.semantic,
                node.action,
                node.enabled,
                &node.style,
                &node.text,
                &node.href,
                &node.placeholder,
                &node.document,
                node.count,
                &node.items,
                (
                    &node.tracks,
                    node.gestures,
                    node.gesture_config,
                    &node.gesture_bindings,
                    node.pointer_action,
                    node.action_item
                )
            )
        )
        .unwrap();
        let id = if node.key == 0 {
            path.clone()
        } else {
            format!("#{}", node.key)
        };
        let label = if !node.accessible_name.is_empty() {
            &node.accessible_name
        } else {
            &node.text
        };
        let detail = if label.is_empty() || node.masked_input() {
            format!(" · {id}")
        } else {
            format!(" · {} · {id}", label.chars().take(48).collect::<String>())
        };
        for (index, component) in node.components.iter().rev().enumerate() {
            if tree.rows.len() == LIMIT {
                break;
            }
            let mut hash = Fingerprint(0xcbf2_9ce4_8422_2325);
            write!(hash, "{:?}", component.values).unwrap();
            let mut component_appearance = appearance;
            component_appearance.target = component
                .key
                .map(appearance::Target::Component)
                .or(appearance.target);
            tree.rows.push(Row {
                name: component.name.clone(),
                detail: component
                    .key
                    .map_or_else(String::new, |key| format!(" · #{key}")),
                identity: component.key.map_or_else(
                    || format!("view-component:{id}:{}:{index}", component.name),
                    |key| format!("component:{key}"),
                ),
                position: path.clone(),
                dom_id: dom_id.clone(),
                #[cfg(feature = "desktop")]
                native_key,
                fingerprint: hash.finish(),
                depth: depth + index,
                component_depth: Some(component_depth + index),
                control: false,
                values: component.values.clone(),
                appearance: component_appearance,
                #[cfg(feature = "agent")]
                global: node.global,
            });
        }
        if tree.rows.len() < LIMIT {
            let mut values = alloc::vec![
                Value::new("Identity", "View", &id),
                Value::new("Semantic", "Prop", &format!("{:?}", node.semantic)),
                Value::new(
                    "Enabled",
                    "Prop",
                    if node.enabled { "true" } else { "false" }
                ),
            ];
            if node.action != 0 {
                values.push(Value::new("Action", "Prop", &format!("{}", node.action)));
            }
            if !node.text.is_empty() && !node.masked_input() {
                values.push(Value::new("Text", "Prop", &node.text));
            }
            if !node.placeholder.is_empty() {
                values.push(Value::new("Placeholder", "Prop", &node.placeholder));
            }
            if !node.accessible_name.is_empty() {
                values.push(Value::new("Accessible name", "Prop", &node.accessible_name));
            }
            if let Some(ViewSource { file, line, column }) = &node.view_source {
                values.push(Value::new(
                    "Source",
                    "Location",
                    &format!("{file}:{line}:{column}"),
                ));
            }
            let padding = node.style.padding;
            if padding != Edges::default() {
                values.push(Value::new(
                    "Padding · T R B L",
                    "Layout",
                    &format!(
                        "{} {} {} {}",
                        padding.top, padding.right, padding.bottom, padding.left
                    ),
                ));
            }
            tree.rows.push(Row {
                name: match node.kind {
                    NodeKind::Container => "View".into(),
                    kind => format!("{kind:?}"),
                },
                detail,
                identity: id,
                position: path.clone(),
                dom_id: dom_id.clone(),
                #[cfg(feature = "desktop")]
                native_key,
                fingerprint: fingerprint.finish(),
                depth: depth + node.components.len(),
                component_depth: None,
                control: matches!(
                    node.kind,
                    NodeKind::Pressable | NodeKind::Input | NodeKind::TextArea
                ) || node.action != 0
                    || node.pointer_action != 0
                    || !node.gesture_bindings.is_empty(),
                values,
                appearance,
                #[cfg(feature = "agent")]
                global: node.global,
            });
        }
    }
    for (index, child) in node.children.iter().enumerate() {
        visit(
            child,
            format!("{path}.{index}"),
            format!("{dom_id}.{index}"),
            crate::render::canvas::child_path(
                native_path,
                node.indexed_rows.map_or(index, |rows| rows.first + index),
            ),
            (
                depth + node.components.len() + 1,
                component_depth + node.components.len(),
            ),
            tree,
        );
    }
}

fn compare(previous: Option<&Tree>, current: &Tree) -> (String, Vec<String>) {
    let mut old: BTreeMap<_, _> = previous
        .into_iter()
        .flat_map(|tree| &tree.rows)
        .map(|row| (row.identity.as_str(), row))
        .collect();
    let (mut added, mut changed) = (0, 0);
    let mut changes = Vec::new();
    for row in &current.rows {
        let reason = match old.remove(row.identity.as_str()) {
            None => {
                added += 1;
                "Mounted"
            }
            Some(before) if before.fingerprint != row.fingerprint => {
                changed += 1;
                "Changed"
            }
            Some(before) if before.position != row.position => {
                changed += 1;
                "Moved"
            }
            _ => continue,
        };
        if changes.len() < 18 {
            changes.push(format!("{reason} · {}{}", row.name, row.detail));
        }
    }
    let removed = old.len();
    changes.extend(
        old.values()
            .take(24usize.saturating_sub(changes.len()))
            .map(|row| format!("Unmounted · {}{}", row.name, row.detail)),
    );
    if let Some(previous) = previous {
        let keys = current
            .model
            .iter()
            .filter(|(key, value)| previous.model.get(*key) != Some(*value))
            .map(|(key, _)| key.clone())
            .take(8)
            .collect::<Vec<_>>();
        if !keys.is_empty() {
            changes.insert(0, format!("State · {}", keys.join(", ")));
        }
    }
    (
        format!(
            "+{added}  ~{changed}  −{removed} · {} evaluated",
            current.evaluated
        ),
        changes,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{View, hooks::Scope};

    #[cfg(any(feature = "desktop", feature = "web"))]
    #[test]
    fn picker_selects_the_control_and_copies_its_source_without_view_values() {
        let root = crate::view! {
            <View>
                <Pressable key={27} action={28}>
                    <Text text="Private label"/>
                </Pressable>
            </View>
        };
        let mut inspector = Inspector::default();
        inspector.capture(1, "/orders", &root, &Model::default(), 0.0, 0.0);
        assert!(inspector.developer_action(1, PICK_FROM_INSPECTOR));
        let label = inspector.tree().unwrap().rows.last().unwrap();
        #[cfg(feature = "desktop")]
        assert!(inspector.pick_native(1, core::iter::once(label.native_key)));
        #[cfg(all(feature = "web", not(feature = "desktop")))]
        assert!({
            let id = label.dom_id.clone();
            inspector.pick_dom(1, &id)
        });
        assert_eq!(inspector.developer_mode(1), DeveloperMode::Closed);
        let reference = inspector.element_reference().unwrap();
        assert!(reference.contains("\"route\":\"/orders\""));
        assert!(reference.contains("\"identity\":\"#27\""));
        assert!(reference.contains("\"kind\":\"Pressable\""));
        assert!(reference.contains("\"action\":28"));
        assert!(reference.contains("development/devtools/mod.rs"));
        assert!(!reference.contains("Private label"));
    }

    #[test]
    fn inspector_edits_a_selected_hooks_typed_state_in_its_own_window() {
        #[allow(non_snake_case)]
        fn CounterView(cx: &mut Scope<'_>) -> Node {
            let count = cx.use_state("count", || 2_u8);
            let doubled = cx.use_memo("double", *count.get(), || *count.get() * 2);
            Node::label().text(format!("{count} · {doubled}", count = count.get()))
        }
        let render = |model: &Model, window| {
            Scope::render(
                model,
                &View {
                    window,
                    route: "/".into(),
                },
                42,
                CounterView,
            )
        };
        let mut inspector = Inspector::default();
        let mut model = Model::default();
        for window in [1, 2] {
            inspector.capture(window, "/", &render(&model, window), &model, 0.0, 0.0);
        }
        inspector.action(WINDOW_ROW + 1, ActionKind::Press, "", &mut model);
        inspector.action(VIEW_ROW, ActionKind::Press, "", &mut model);
        let highlight = inspector.highlight_row(VIEW_ROW).unwrap();
        assert_eq!((highlight.window, highlight.name), (2, "CounterView"));
        let picked = inspector.picked(inspector.tree().unwrap()).unwrap();
        assert_eq!(
            picked
                .values
                .iter()
                .find(|value| value.name == "double")
                .unwrap()
                .value,
            "4"
        );
        let state_row = picked
            .values
            .iter()
            .position(|value| value.name == "count" && value.slot.is_some())
            .unwrap();
        inspector.action(
            EDIT_ROW + state_row as u64,
            ActionKind::Press,
            "",
            &mut model,
        );
        inspector.action(EDIT_INPUT, ActionKind::Change, "256", &mut model);
        assert_eq!(
            inspector.action(EDIT_APPLY, ActionKind::Press, "", &mut model),
            None
        );
        assert!(inspector.editor.as_ref().unwrap().error.is_some());
        assert_eq!(render(&model, 2).text, "2 · 4");

        inspector.action(EDIT_INPUT, ActionKind::Change, "12", &mut model);
        assert_eq!(
            inspector.action(EDIT_INPUT, ActionKind::Submit, "12", &mut model),
            Some(2)
        );
        assert_eq!(render(&model, 2).text, "12 · 24");
        assert_eq!(render(&model, 1).text, "2 · 4");
    }

    #[test]
    fn named_views_map_to_the_same_mount_after_a_keyed_parent() {
        struct Frame;
        #[crate::component]
        #[allow(non_snake_case)]
        fn CounterLabel() -> Node {
            Node::label().text("Count")
        }
        let root = Node::row()
            .key(42)
            .theme(Theme::Light)
            .child(CounterLabel())
            .component_type::<Frame>();
        let mut inspector = Inspector::default();
        inspector.capture(1, "/", &root, &Model::default(), 0.0, 0.0);
        assert_eq!(inspector.panel().style.theme, Some(Theme::Light));
        let frame = inspector.highlight_row(VIEW_ROW).unwrap();
        assert_eq!((frame.name, frame.dom_id), ("Frame", "k2a"));
        let counter = inspector.highlight_row(VIEW_ROW + 2).unwrap();
        assert_eq!((counter.name, counter.dom_id), ("CounterLabel", "k2a.0"));
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn native_highlight_respects_viewport_clipping_and_the_active_theme() {
        use crate::{Canvas, Color, ImageFit, Point, Rect, Size, Ui};

        #[derive(Default)]
        struct CanvasLog(Vec<(Rect, Color)>);

        impl Canvas for CanvasLog {
            fn fill(&mut self, bounds: Rect, color: Color, _: f32) {
                self.0.push((bounds, color));
            }
            fn text(&mut self, _: Point, _: &str, _: &str, _: f32, _: bool, _: Color) {}
            fn measure_text(&mut self, text: &str, _: &str, _: f32, _: bool) -> f32 {
                text.chars().count() as f32 * 6.0
            }
            fn image(&mut self, _: Rect, _: &str, _: ImageFit) {}
            fn push_clip(&mut self, _: Rect) {}
            fn pop_clip(&mut self) {}
        }

        for theme in [Theme::Light, Theme::Dark] {
            let root = Node::column().theme(theme).padding(8.0).child(
                Node::scroll_view()
                    .key(94)
                    .height(32.0)
                    .child(Node::spacer().height(20.0))
                    .child(Node::column().height(32.0).named_component("CounterView")),
            );
            let mut inspector = Inspector::default();
            inspector.capture(1, "/", &root, &Model::default(), 0.0, 0.0);
            assert!(inspector.hover(Some(VIEW_ROW + 3)));
            let size = Size::new(120.0, 90.0);
            let mut ui = Ui::new();
            let mut canvas = CanvasLog::default();
            let tint = ColorRole::InspectTint.resolve(theme);
            ui.paint_inspected(
                &root,
                size,
                &mut canvas,
                crate::Edges::default(),
                inspector.highlight(),
                false,
            );
            assert!(
                canvas
                    .0
                    .contains(&(Rect::new(8.0, 28.0, 104.0, 12.0), tint))
            );
            assert!(inspector.hover(None));
            canvas.0.clear();
            ui.paint_inspected(
                &root,
                size,
                &mut canvas,
                crate::Edges::default(),
                inspector.highlight(),
                true,
            );
            assert!(!canvas.0.iter().any(|&(_, color)| color == tint));
            assert!(inspector.developer_action(1, PICK_ELEMENT));
            assert!(inspector.pick_native(1, ui.inspected_keys_at(Point::new(20.0, 35.0))));
            let picked = inspector.picked_element(1).unwrap();
            assert_eq!(
                ui.inspected_frame(picked.native_key),
                Some(Rect::new(8.0, 28.0, 104.0, 32.0)),
            );
            assert!(
                !ui.inspected_keys_at(Point::new(20.0, 45.0))
                    .any(|key| key == picked.native_key)
            );
            assert!(inspector.dismiss_dev_menu(1));
            assert!(inspector.picked_element(1).is_none());
        }
    }
}
#[cfg(any(feature = "desktop", feature = "web"))]
#[test]
fn sibling_identity_warnings_are_reported_once_until_the_conflict_changes() {
    let child = |key| Node::label().key(key).text("Item");
    let tree = |second| Node::column().children([child(7), child(second)]);
    let mut inspector = Inspector::default();
    inspector.observe_tree(1, "/", &tree(7), 0.0);
    inspector.observe_tree(1, "/", &tree(7), 2_000.0);
    assert_eq!(inspector.diagnostics().len(), 1);
    inspector.observe_tree(1, "/", &tree(8), 4_000.0);
    inspector.observe_tree(1, "/", &tree(7), 6_000.0);
    assert_eq!(inspector.diagnostics().len(), 2);
}
