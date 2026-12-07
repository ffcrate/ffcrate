use alloc::{
    boxed::Box,
    collections::{BTreeMap, BTreeSet},
    vec::Vec,
};

use crate::{
    Action, Affine, AnimationOptions, AnimationPhase, Canvas, Inline, LayoutPreset,
    LayoutTransition, Node, Point, Pose, PresenceMode, Rect,
    animation::{
        AnimationEnd, PhaseClip, PresenceSpec, SELECTION_DURATION, SELECTION_EASING, layout_input,
    },
};

use super::{Ui, child_path, layout_cache::LayoutCache, screen_path, scroll, visual};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Identity {
    Global(u64, u8),
    Key(u64, u8),
    Path(u64, u8),
}

impl Identity {
    fn new(node: &Node, path: u64) -> Self {
        let kind = node.kind as u8;
        if let Some(global) = node.global {
            Self::Global(global.key(), kind)
        } else if node.key != 0 {
            Self::Key(node.key, kind)
        } else {
            Self::Path(path, kind)
        }
    }

    fn seed(self) -> u64 {
        match self {
            Self::Global(id, _) | Self::Key(id, _) | Self::Path(id, _) => id,
        }
    }
}

#[derive(Clone, Copy)]
struct Group {
    id: Identity,
    spec: PresenceSpec,
}

#[derive(Clone, Copy)]
struct Mount {
    group: Option<Group>,
    exit_parent: Option<Identity>,
    animated: bool,
    layout_scope: Option<LayoutScope>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct LayoutScope {
    parent: Option<Identity>,
    input: u64,
    sort: u64,
}

struct ClipRun {
    clip: PhaseClip,
    started: u64,
    interrupted: Option<Pose>,
    end: AnimationEnd,
}

impl ClipRun {
    fn sample(&self, now: u64, seed: u64, reduced: bool) -> (Pose, bool) {
        let (phase, active) =
            self.clip
                .options
                .phase(now.saturating_sub(self.started), seed, reduced);
        (self.clip.sample(phase, self.interrupted), active)
    }
}

struct LayoutRun {
    start: Rect,
    started: u64,
    fade_from: f32,
    transition: LayoutTransition,
    end: AnimationEnd,
}

impl LayoutRun {
    fn sample(&self, target: Rect, now: u64, seed: u64, reduced: bool) -> (Rect, Pose, bool) {
        let (phase, active) =
            self.transition
                .options
                .phase(now.saturating_sub(self.started), seed, reduced);
        let frame = self.transition.sample(phase);
        let pose = frame
            .pose
            .opacity(frame.pose.opacity + (self.fade_from - 1.0) * (1.0 - phase));
        (frame.bounds(self.start, target), pose, active)
    }
}

struct LayoutState {
    target: Rect,
    origin: Point,
    scope: LayoutScope,
    run: Option<LayoutRun>,
}

struct Snapshot {
    node: Node,
    path: u64,
    right_to_left: bool,
    area: Rect,
    clip: Rect,
    ancestor: Affine,
    layout: Affine,
    retained_layout: Option<Box<LayoutCache>>,
    toast_progress: Option<f32>,
    order: u64,
    frame: u64,
}

struct Exit {
    snapshot: Snapshot,
    group: Option<Identity>,
    run: ClipRun,
    ui: Box<Ui>,
}

#[derive(Default)]
struct Record {
    mount: Option<Mount>,
    entered: bool,
    enter: Option<ClipRun>,
    held_pose: Option<Pose>,
    layout: Option<LayoutState>,
    snapshot: Option<Snapshot>,
    number: Option<Scalar>,
    ring: Option<Scalar>,
    selection: Option<Selection>,
}

struct Selection {
    key: u64,
    from: Rect,
    target: Rect,
    started: u64,
}

impl Selection {
    fn sample(&self, now: u64, reduced: bool) -> (Rect, bool) {
        let elapsed = now.saturating_sub(self.started);
        if reduced || elapsed >= u64::from(SELECTION_DURATION) || self.from == self.target {
            return (self.target, false);
        }
        let progress = elapsed as f32 / SELECTION_DURATION as f32;
        let frame = LayoutTransition::new(LayoutPreset::Linear)
            .easing(SELECTION_EASING)
            .sample(progress);
        (frame.bounds(self.from, self.target), true)
    }
}

struct Scalar {
    from: f64,
    target: f64,
    options: AnimationOptions,
    started: u64,
}

impl Scalar {
    fn sample(&self, now: u64, seed: u64, reduced: bool) -> (f64, bool) {
        let (phase, active) = self
            .options
            .phase(now.saturating_sub(self.started), seed, reduced);
        if !active {
            return (self.target, false);
        }
        let time = f64::from(self.options.ease(phase));
        // Weighted endpoints avoid overflow when retargeting between large opposite numbers.
        let value = self.from * (1.0 - time) + self.target * time;
        (
            if value.is_finite() {
                value
            } else {
                self.target
            },
            self.from != self.target,
        )
    }
}

#[derive(Clone, Copy)]
pub(super) struct Presentation {
    pub(super) pose: Pose,
    pub(super) geometry: Affine,
    pub(super) opacity: f32,
    pub(super) waiting: bool,
    pub(super) toast_progress: Option<f32>,
}

impl Default for Presentation {
    fn default() -> Self {
        Self {
            pose: Pose::IDENTITY,
            geometry: Affine::IDENTITY,
            opacity: 1.0,
            waiting: false,
            toast_progress: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Lifecycle {
    records: BTreeMap<Identity, Record>,
    mounted: BTreeMap<Identity, Mount>,
    groups: BTreeSet<Identity>,
    new_groups: BTreeSet<Identity>,
    waiting: BTreeSet<Identity>,
    exits: BTreeMap<Identity, Exit>,
    pub(super) events: Vec<Action>,
    pub(super) active: bool,
    frame: u64,
    order: u64,
    now: u64,
    reduced: bool,
}

pub(super) fn path(node: &Node, path: u64) -> u64 {
    let path = node.global.map_or(path, crate::GlobalId::path);
    node.navigation.as_ref().map_or(path, screen_path)
}

pub(super) fn tracks(node: &Node) -> bool {
    node.entering.is_some()
        || node.exiting.is_some()
        || node.layout_motion.is_some()
        || node.number_motion.is_some()
        || node.ring.is_some()
        || node.selection_strip()
}

pub(super) fn has_tracks(node: &Node) -> bool {
    tracks(node)
        || node.presence.is_some()
        || node.children.iter().any(has_tracks)
        || node.document.as_ref().is_some_and(|document| {
            document
                .items()
                .iter()
                .any(|item| matches!(item, Inline::Widget { node, .. } if has_tracks(node)))
        })
}

impl Lifecycle {
    pub(super) fn retain_exit_layouts(&mut self, cache: &mut LayoutCache) {
        for record in self.records.values_mut() {
            if let Some(snapshot) = &mut record.snapshot
                && let Some(id) = snapshot.node.global
                && let Some(layout) = cache.take_layer(id)
            {
                snapshot.retained_layout = Some(Box::new(layout));
            }
        }
    }

    pub(super) fn selection(
        &mut self,
        node: &Node,
        path: u64,
        target: Option<(u64, Rect)>,
    ) -> Option<Rect> {
        let record = self.records.entry(Identity::new(node, path)).or_default();
        let Some((key, target)) = target else {
            record.selection = None;
            return None;
        };
        let now = self.now;
        let track = record.selection.get_or_insert(Selection {
            key,
            from: target,
            target,
            started: now,
        });
        if track.key != key {
            *track = Selection {
                key,
                from: track.sample(now, self.reduced).0,
                target,
                started: now,
            };
        } else if track.target != target {
            // Reflow the current choice with its strip without starting another slide.
            track.from = target;
            track.target = target;
        }
        let (frame, active) = track.sample(now, self.reduced);
        if !active {
            track.from = track.target;
        }
        self.active |= active;
        Some(frame)
    }

    pub(super) fn needed(&self) -> bool {
        !self.records.is_empty() || !self.exits.is_empty() || !self.groups.is_empty()
    }

    pub(super) fn begin(
        &mut self,
        tree: Option<(&Node, &[crate::widgets::layers::Entry])>,
        now: u64,
        reduced: bool,
        scroll: &BTreeMap<u64, scroll::Position>,
    ) {
        self.now = now;
        self.reduced = reduced;
        self.frame = self.frame.wrapping_add(1);
        self.order = 0;
        self.active = false;
        if let Some((root, layers)) = tree {
            self.reconcile(root, layers, scroll);
        } else {
            self.new_groups.clone_from(&self.groups);
        }
        self.waiting.clear();
        let mounted = &self.mounted;
        self.exits.retain(|id, exit| {
            let mounted = mounted.get(id);
            if mounted.is_some_and(|mount| !mount.animated) {
                self.events.extend(exit.run.end.action(false));
                return false;
            }
            let (_, active) = exit.run.sample(now, id.seed(), reduced);
            if active && mounted.is_none() {
                self.waiting.extend(exit.group);
            } else if !active {
                self.events.extend(exit.run.end.action(true));
            }
            active
        });
        self.active = !self.exits.is_empty();
    }

    fn reconcile(
        &mut self,
        root: &Node,
        layers: &[crate::widgets::layers::Entry],
        scroll: &BTreeMap<u64, scroll::Position>,
    ) {
        let now = self.now;
        let reduced = self.reduced;
        self.mounted.clear();
        self.new_groups.clear();
        self.visit(root, 1, None, None, None, true);
        for layer in layers {
            self.visit(&layer.node, 1, None, None, None, true);
        }
        core::mem::swap(&mut self.groups, &mut self.new_groups);
        let previous = core::mem::take(&mut self.records);
        let removal_owner: BTreeSet<_> = previous
            .iter()
            .filter_map(|(&id, record)| {
                record
                    .snapshot
                    .as_ref()
                    .filter(|snapshot| snapshot.frame.wrapping_add(1) == self.frame)
                    .map(|_| id)
            })
            .collect();
        // An exiting ancestor already paints its snapshot, including the child.
        let mounted = &self.mounted;
        for (id, mut record) in previous {
            let mount = mounted.get(&id).copied();
            if let Some(mount) = mount.filter(|mount| mount.animated) {
                record.mount = Some(mount);
                self.records.insert(id, record);
                continue;
            }
            let interrupted = record
                .enter
                .take()
                .map(|run| {
                    let (pose, active) = run.sample(now, id.seed(), reduced);
                    self.events.extend(run.end.action(!active));
                    pose
                })
                .or(record.held_pose.filter(|pose| *pose != Pose::IDENTITY));
            if let Some(run) = record.layout.and_then(|layout| layout.run) {
                self.events.extend(run.end.action(false));
            }
            if mount.is_some() {
                continue;
            }
            let Some(mut snapshot) = record.snapshot else {
                continue;
            };
            let Some(exiting) = &snapshot.node.exiting else {
                continue;
            };
            let covered = record
                .mount
                .and_then(|mount| mount.exit_parent)
                .is_some_and(|parent| {
                    !mounted.contains_key(&parent) && removal_owner.contains(&parent)
                });
            let end = AnimationEnd {
                target: visual::key(&snapshot.node, id.seed()),
                action: exiting.0.options.finish,
                phase: AnimationPhase::Exiting,
            };
            if covered
                || snapshot.frame.wrapping_add(1) != self.frame
                || exiting.0.options.immediate(reduced)
            {
                self.events.extend(end.action(true));
                continue;
            }
            let group = record
                .mount
                .and_then(|mount| mount.group)
                .map(|group| group.id);
            let run = ClipRun {
                clip: exiting.0.clone(),
                started: now,
                interrupted,
                end,
            };
            let mut ui = Box::new(Ui {
                now,
                painting_exit: true,
                right_to_left: snapshot.right_to_left,
                toast_timers: super::toast::Timers::exit_snapshot(snapshot.toast_progress),
                ..Ui::default()
            });
            ui.set_reduced_motion(true);
            if let Some(layout) = snapshot.retained_layout.take() {
                ui.layout_cache = *layout;
            }
            ui.scroll = scroll
                .iter()
                .map(|(&key, position)| (key, position.frozen()))
                .collect();
            self.exits.insert(
                id,
                Exit {
                    snapshot,
                    group,
                    run,
                    ui,
                },
            );
        }
    }

    fn visit(
        &mut self,
        node: &Node,
        raw_path: u64,
        mut group: Option<Group>,
        exit_parent: Option<Identity>,
        parent_scope: Option<LayoutScope>,
        inline: bool,
    ) {
        let path = path(node, raw_path);
        let id = Identity::new(node, path);
        if let Some(spec) = node.presence {
            group = Some(Group { id, spec });
            self.new_groups.insert(id);
        }
        let animated = tracks(node);
        if animated || self.records.contains_key(&id) || self.exits.contains_key(&id) {
            self.mounted.insert(
                id,
                Mount {
                    group,
                    exit_parent,
                    animated,
                    layout_scope: node.layout_motion.as_ref().map(|_| {
                        parent_scope.unwrap_or_else(|| LayoutScope {
                            parent: None,
                            input: layout_input::node(node),
                            sort: 0,
                        })
                    }),
                },
            );
        }
        let exit_parent = if node.exiting.is_some() {
            Some(id)
        } else {
            exit_parent
        };
        let scope = node
            .children
            .iter()
            .any(|child| child.layout_motion.is_some())
            .then(|| LayoutScope {
                parent: Some(id),
                input: layout_input::container(node),
                sort: 0,
            });
        for (index, child) in node.children.iter().enumerate() {
            self.visit(
                child,
                child_path(path, index),
                group,
                exit_parent,
                scope,
                inline,
            );
        }
        if inline && let Some(document) = &node.document {
            for (index, item) in document.items().iter().enumerate() {
                if let Inline::Widget { node, .. } = item {
                    let scope = child_path(path, index);
                    let mut node = node.clone();
                    super::scope_keys(&mut node, scope);
                    self.visit(&node, scope, group, exit_parent, None, false);
                }
            }
        }
    }

    pub(super) fn present(
        &mut self,
        node: &Node,
        path: u64,
        area: Rect,
        origin: Point,
        sort: u64,
    ) -> Presentation {
        if !tracks(node) {
            return Presentation::default();
        }
        let id = Identity::new(node, path);
        let now = self.now;
        let reduced = self.reduced;
        let seed = id.seed();
        let mount = self.mounted.get(&id).copied();
        let record = self.records.entry(id).or_default();
        record.mount = mount;
        if node.exiting.is_none() {
            record.snapshot = None;
        }
        let mut display = Presentation::default();
        let revived = self.exits.remove(&id);
        if !record.entered
            && revived.is_none()
            && node.entering.is_some()
            && mount.and_then(|mount| mount.group).is_some_and(|group| {
                group.spec.mode == PresenceMode::Wait && self.waiting.contains(&group.id)
            })
        {
            display.waiting = true;
            return display;
        }
        if !record.entered {
            record.entered = true;
            let interrupted = revived.as_ref().map(|exit| {
                self.events.extend(exit.run.end.action(false));
                exit.run.sample(now, seed, reduced).0
            });
            let skip = mount
                .and_then(|mount| mount.group)
                .is_some_and(|group| !group.spec.initial && !self.new_groups.contains(&group.id));
            if let Some(entering) = &node.entering
                && (!skip || interrupted.is_some())
            {
                record.enter = Some(ClipRun {
                    clip: entering.0.clone(),
                    started: now,
                    interrupted,
                    end: AnimationEnd {
                        target: visual::key(node, path),
                        action: entering.0.options.finish,
                        phase: AnimationPhase::Entering,
                    },
                });
            }
        }
        if let Some(run) = &record.enter {
            let (pose, active) = run.sample(now, seed, reduced);
            display.pose = pose;
            self.active |= active;
            if !active {
                self.events.extend(run.end.action(true));
                record.enter = None;
                // A custom entering endpoint becomes the retained presentation.
                record.held_pose = Some(pose);
            }
        } else if let Some(pose) = record.held_pose {
            display.pose = pose;
        }
        if let (Some(transition), Some(mut scope)) = (
            &node.layout_motion,
            mount.and_then(|mount| mount.layout_scope),
        ) {
            scope.sort = sort;
            let target = Rect::new(
                area.x - origin.x,
                area.y - origin.y,
                area.width,
                area.height,
            );
            let state = record.layout.get_or_insert(LayoutState {
                target,
                origin,
                scope,
                run: None,
            });
            let moved = state.scope.parent != scope.parent;
            if (state.target != target || (moved && state.origin != origin)) && state.scope != scope
            {
                let (mut start, alpha) = state.run.take().map_or((state.target, 1.0), |run| {
                    let (bounds, pose, active) = run.sample(state.target, now, seed, reduced);
                    self.events.extend(run.end.action(!active));
                    (bounds, pose.opacity)
                });
                if moved {
                    start.x += state.origin.x - origin.x;
                    start.y += state.origin.y - origin.y;
                }
                state.run = Some(LayoutRun {
                    start,
                    fade_from: alpha,
                    started: now,
                    transition: (**transition).clone(),
                    end: AnimationEnd {
                        target: visual::key(node, path),
                        action: transition.options.finish,
                        phase: AnimationPhase::Layout,
                    },
                });
            } else if state.target != target
                && let Some(run) = &mut state.run
            {
                // An ancestor resize moves both ends of an in-flight transition.
                let previous = state.target;
                run.start.x += target.x - previous.x;
                run.start.y += target.y - previous.y;
                run.start.width = (run.start.width + target.width - previous.width).max(0.0);
                run.start.height = (run.start.height + target.height - previous.height).max(0.0);
            }
            state.target = target;
            state.scope = scope;
            state.origin = origin;
            if let Some(run) = &state.run {
                let (mut bounds, pose, active) = run.sample(target, now, seed, reduced);
                bounds.x += origin.x;
                bounds.y += origin.y;
                display.geometry = Affine::pose(pose, area).then(Affine::between(area, bounds));
                display.opacity = pose.opacity;
                self.active |= active;
                if !active {
                    self.events.extend(run.end.action(true));
                    state.run = None;
                }
            }
        } else if let Some(run) = record.layout.take().and_then(|layout| layout.run) {
            self.events.extend(run.end.action(false));
        }
        display
    }

    pub(super) fn remember(
        &mut self,
        node: &Node,
        raw_path: u64,
        geometry: (Rect, Rect, Affine),
        right_to_left: bool,
        display: Presentation,
    ) {
        if node.exiting.is_none() {
            return;
        }
        let id = Identity::new(node, raw_path);
        let record = self.records.entry(id).or_default();
        let (area, clip, ancestor) = geometry;
        self.order = self.order.wrapping_add(1);
        let stamp = (self.order, self.frame);
        let mut snapshot = record.snapshot.take().unwrap_or_else(|| Snapshot {
            node: node.clone(),
            path: raw_path,
            right_to_left,
            area,
            clip,
            ancestor,
            layout: display.geometry,
            retained_layout: None,
            toast_progress: display.toast_progress,
            order: stamp.0,
            frame: stamp.1,
        });
        if snapshot.node != *node {
            snapshot.node.clone_from(node);
        }
        snapshot.path = raw_path;
        snapshot.right_to_left = right_to_left;
        snapshot.area = area;
        snapshot.clip = ancestor.bounds(clip);
        snapshot.ancestor = ancestor;
        snapshot.layout = display.geometry;
        snapshot.retained_layout = None;
        snapshot.toast_progress = display.toast_progress;
        snapshot.order = stamp.0;
        snapshot.frame = stamp.1;
        record.snapshot = Some(snapshot);
    }

    pub(super) fn scalar(
        &mut self,
        node: &Node,
        path: u64,
        target: f64,
        initial: Option<f64>,
        options: AnimationOptions,
        ring: bool,
    ) -> f64 {
        let id = Identity::new(node, path);
        let record = self.records.entry(id).or_default();
        let slot = if ring {
            &mut record.ring
        } else {
            &mut record.number
        };
        let now = self.now;
        let reduced = self.reduced;
        let track = slot.get_or_insert(Scalar {
            from: initial.unwrap_or(target),
            target,
            options,
            started: now,
        });
        if track.target != target {
            *track = Scalar {
                from: track.sample(now, id.seed(), reduced).0,
                target,
                options,
                started: now,
            };
        }
        let (value, active) = track.sample(now, id.seed(), reduced);
        if !active {
            track.from = track.target;
        }
        self.active |= active;
        value
    }

    pub(super) fn untracked_ring(&mut self, node: &Node, path: u64) {
        let id = Identity::new(node, path);
        if let Some(record) = self.records.get_mut(&id) {
            record.ring = None;
        }
    }

    pub(super) fn paint_exits(&mut self, canvas: &mut dyn Canvas, retained: bool) {
        let mut exits: Vec<_> = self.exits.iter_mut().collect();
        exits.sort_by_key(|(_, exit)| exit.snapshot.order);
        for (id, exit) in exits {
            let (pose, active) = exit.run.sample(self.now, id.seed(), self.reduced);
            if !active || pose.opacity <= 0.0 {
                continue;
            }
            let snapshot = &exit.snapshot;
            let transform = Affine::pose(pose, snapshot.area)
                .then(snapshot.layout)
                .then(snapshot.ancestor);
            let screen_area = transform.bounds(snapshot.area);
            if !screen_area.intersection(snapshot.clip).visible() {
                continue;
            }
            canvas.push_clip(snapshot.clip);
            let transformed = canvas.push_transform(transform);
            let (area, clip) = if transformed {
                let clip = transform
                    .inverse()
                    .map_or(snapshot.area, |inverse| inverse.bounds(snapshot.clip));
                (snapshot.area, clip)
            } else {
                (screen_area, snapshot.clip)
            };
            exit.ui.layout_cache.enabled = retained;
            if snapshot.right_to_left {
                canvas.set_text_direction(true);
            }
            exit.ui.paint_exit_snapshot(
                &snapshot.node,
                area,
                clip,
                snapshot.path,
                pose.opacity,
                canvas,
            );
            if snapshot.right_to_left {
                canvas.set_text_direction(false);
            }
            if transformed {
                canvas.pop_transform();
            }
            canvas.pop_clip();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Edges, Event, GlobalId, ImageFit, Placement, Popup, Size};
    use alloc::{format, string::String};

    #[derive(Default)]
    struct TextCanvas {
        text: Vec<String>,
        measured: usize,
    }

    impl Canvas for TextCanvas {
        fn fill(&mut self, _: Rect, _: Color, _: f32) {}
        fn text(&mut self, _: Point, value: &str, _: &str, _: f32, _: bool, _: Color) {
            self.text.push(value.into());
        }
        fn measure_text(&mut self, value: &str, _: &str, _: f32, _: bool) -> f32 {
            self.measured += 1;
            value.len() as f32 * 6.0
        }
        fn image(&mut self, _: Rect, _: &str, _: ImageFit) {}
        fn push_clip(&mut self, _: Rect) {}
        fn pop_clip(&mut self) {}
    }

    #[test]
    fn exit_preserves_an_unkeyed_scroll_view_and_reuses_its_layout() {
        check_scrolled_exit(false);
        check_scrolled_exit(true);
    }

    fn check_scrolled_exit(portal: bool) {
        let document = Node::column().children((0..20).map(|row| {
            Node::label()
                .text(format!("Row {row} has wrapped text with several words"))
                .height(34.0)
                .wrap(true)
        }));
        let panel = Node::column()
            .width(150.0)
            .height(60.0)
            .child(Node::scroll_view().flex(1.0).child(document))
            .exiting(crate::Exiting::preset(crate::PresencePreset::Fade(None)).duration(160));
        let open = Node::stack().child(Node::view()).child(if portal {
            Popup::new(GlobalId::new(99), 0, panel)
                .placement(Placement::TopStart)
                .into()
        } else {
            panel
        });
        let closed = Node::stack();
        let mut ui = Ui::new();
        let mut canvas = TextCanvas::default();
        let paint = |ui: &mut Ui, node: &Node, canvas: &mut TextCanvas| {
            canvas.text.clear();
            canvas.measured = 0;
            ui.paint_frame(node, Size::new(170.0, 90.0), Edges::default(), canvas, true);
        };

        paint(&mut ui, &open, &mut canvas);
        let top = canvas.text.clone();
        assert!(
            ui.event(Event::Wheel {
                position: Point::new(30.0, 35.0),
                dx: 0.0,
                dy: 102.0
            })
            .redraw
        );
        paint(&mut ui, &open, &mut canvas);
        let expected = canvas.text.clone();
        assert!(!expected.is_empty() && expected != top);

        ui.invalidate_layout();
        paint(&mut ui, &closed, &mut canvas);
        assert_eq!(canvas.text, expected);
        if portal {
            assert_eq!(
                canvas.measured, 0,
                "the first exit frame keeps the layer's layout"
            );
        }
        ui.event(Event::Tick(48));
        paint(&mut ui, &closed, &mut canvas);
        assert_eq!(canvas.text, expected);
        assert_eq!(canvas.measured, 0);
    }
}
