use alloc::{collections::BTreeMap, rc::Rc, vec::Vec};

use crate::{
    Axis, Canvas, ColorRole, Edges, Key, Modifiers, Node, NodeKind, Point, PointerEvent,
    PointerPhase, Pose, Rect, Theme,
    dnd::{self, Layout, Projection, Reorder, Role, Sortable, Transfer},
};

use super::{Hit, Ui, UiResponse, paint_outline, snapshot::Snapshot};

#[derive(Default)]
pub(super) struct State {
    groups: BTreeMap<u64, Group>,
    items: Vec<Item>,
    drag: Option<Drag>,
    copies: Option<Copies>,
    landing: Option<Landing>,
    projection: Option<Projection>,
    board_view: Option<(Transfer, Rc<Node>)>,
    slot_keys: BTreeMap<u64, u64>,
    revision: u64,
    scrolled: Option<Point>,
    pub(super) needs_frame: bool,
}

struct Copies {
    overlay: Snapshot,
    placeholder: Option<Snapshot>,
}

#[derive(Clone, Copy)]
struct Group {
    config: Sortable,
    visible: Rect,
    scroll: Option<u64>,
}

#[derive(Clone, Copy)]
struct Item {
    group: u64,
    key: u64,
    area: Rect,
    presented: Rect,
    visible: Rect,
    enabled: bool,
    theme: Theme,
    radius: f32,
}

#[derive(Clone, Copy)]
struct Drag {
    group: Sortable,
    source: u64,
    handle: u64,
    over: u64,
    transfer: Option<Transfer>,
    sensor: Sensor,
}

impl Drag {
    fn column(self) -> u64 {
        self.transfer
            .map_or(self.group.key, |change| change.destination)
    }
}

#[derive(Clone, Copy)]
enum Sensor {
    Keyboard,
    Pointer(Pointer),
}

#[derive(Clone, Copy)]
struct Pointer {
    id: u32,
    start: Point,
    point: Point,
    origin: Rect,
    picked_up: Option<u64>,
}

impl Pointer {
    fn frame(self) -> Rect {
        let shift = self.point.delta(self.start);
        Rect::new(
            self.origin.x + shift.x,
            self.origin.y + shift.y,
            self.origin.width,
            self.origin.height,
        )
    }

    fn pose(self, config: Sortable, now: u64, reduced: bool) -> Pose {
        let animation = config.pickup;
        if reduced {
            return Pose::IDENTITY;
        }
        let phase = progress(now, self.picked_up.unwrap_or(now), animation.duration);
        Pose::IDENTITY.blend(animation.pose, animation.easing.sample(phase))
    }
}

#[derive(Clone, Copy)]
struct Landing {
    group: Sortable,
    source: u64,
    destination: u64,
    handle: u64,
    from: Rect,
    pose: Pose,
    started: u64,
}

fn progress(now: u64, start: u64, duration: u32) -> f32 {
    if duration == 0 {
        1.0
    } else {
        (now.saturating_sub(start) as f32 / duration as f32).min(1.0)
    }
}

impl State {
    pub(super) fn begin_frame(&mut self, root: &Node, changed: bool, now: u64, reduced: bool) {
        self.groups.clear();
        self.items.clear();
        self.slot_keys.clear();
        self.needs_frame = false;
        if changed
            && self
                .drag
                .is_some_and(|drag| !dnd::mounted_item(root, drag.group, drag.source))
        {
            self.cancel();
        }
        if changed
            && let Some(drag) = &mut self.drag
            && drag.over != drag.source
            && !dnd::mounted_item(root, drag.group, drag.over)
        {
            drag.over = drag.source;
        }
        if changed
            && let Some(drag) = &mut self.drag
            && let Some(change) = drag.transfer
        {
            let valid = dnd::mounted_group(root, change.destination).is_some_and(|group| {
                group.board == drag.group.board
                    && change
                        .before
                        .is_none_or(|item| dnd::mounted_item(root, group, item))
            });
            if !valid {
                drag.transfer = None;
            }
        }
        if self.landing.is_some_and(|landing| {
            reduced
                || progress(now, landing.started, landing.group.drop.duration) >= 1.0
                || changed
                    && !dnd::mounted_item(root, landing.group, landing.source)
                    && !dnd::mounted_group(root, landing.destination).is_some_and(|group| {
                        group.board == landing.group.board
                            && dnd::mounted_item(root, group, landing.source)
                    })
        }) {
            self.landing = None;
            self.copies = None;
        }
        let next = self
            .drag
            .filter(|drag| {
                !drag.group.insertion_indicator
                    && drag.transfer.is_none()
                    && drag.source != drag.over
            })
            .map(|drag| Projection {
                group: drag.group.key,
                change: Reorder::new(drag.source, drag.over, drag.group.mode),
            });
        if self.projection != next {
            self.projection = next;
            self.revision = self.revision.wrapping_add(1).max(1);
        }
    }

    pub(super) fn board_view(&mut self, root: &Node, changed: bool) -> (Option<Rc<Node>>, bool) {
        let next = self
            .drag
            .filter(|drag| !drag.group.insertion_indicator)
            .and_then(|drag| drag.transfer);
        let previous = self.board_view.as_ref().map(|(change, _)| *change);
        if next != previous || changed && next.is_some() {
            self.board_view = next.and_then(|change| {
                dnd::project_transfer(root, change).map(|view| (change, Rc::new(view)))
            });
        }
        (
            self.board_view.as_ref().map(|(_, view)| Rc::clone(view)),
            next != previous,
        )
    }

    pub(super) fn projection(&self) -> Option<Projection> {
        self.projection
    }

    pub(super) fn register_slots(&mut self, node: &Node) {
        if let Some(projection) = self.projection
            && let Some(order) = projection.order(&node.children)
        {
            for (slot, index) in order.into_iter().enumerate() {
                if slot != index {
                    self.slot_keys
                        .insert(node.children[index].key, node.children[slot].key);
                }
            }
        }
    }

    pub(super) fn layout_revision(&self, node: &Node) -> u64 {
        match node.sortable.as_deref() {
            Some(Role::Item { group, .. })
                if self
                    .projection
                    .is_some_and(|projection| projection.group == *group) =>
            {
                self.revision
            }
            _ => 0,
        }
    }

    pub(super) fn record(
        &mut self,
        node: &Node,
        area: Rect,
        visible: Rect,
        scroll: Option<u64>,
        rtl: bool,
    ) {
        if node.inert || node.key == 0 {
            return;
        }
        match node.sortable.as_deref() {
            Some(Role::Group(config))
                if node.enabled && config.action != 0 && visible.visible() =>
            {
                let scroll = if matches!(
                    node.kind,
                    NodeKind::ScrollView | NodeKind::VirtualRows | NodeKind::FlashList
                ) {
                    Some(node.key)
                } else {
                    scroll
                };
                self.groups.insert(
                    config.key,
                    Group {
                        config: *config,
                        visible,
                        scroll,
                    },
                );
            }
            Some(Role::Item {
                group,
                placeholder,
                overlay,
            }) if self.groups.contains_key(group) => {
                let theme = node.style.theme.unwrap_or_default();
                self.items.push(Item {
                    group: *group,
                    key: node.key,
                    area,
                    presented: area,
                    visible,
                    enabled: node.enabled,
                    theme,
                    radius: node.style.radius.max(5.0),
                });
                if self.conceals(*group, node.key) && self.copies.is_none() {
                    self.copies = Some(Copies {
                        overlay: match overlay {
                            Some(custom) => Snapshot::new((**custom).clone(), theme, rtl, true),
                            None => Snapshot::new(node.clone(), theme, rtl, false),
                        },
                        placeholder: placeholder
                            .as_ref()
                            .map(|custom| Snapshot::new((**custom).clone(), theme, rtl, true)),
                    });
                }
            }
            _ => {}
        }
    }

    pub(super) fn cancel(&mut self) -> bool {
        self.copies = None;
        self.scrolled = None;
        let was_landing = self.landing.take().is_some();
        self.drag.take().is_some() || was_landing
    }

    pub(super) fn grabbing(&self) -> bool {
        self.drag.is_some_and(
            |drag| matches!(drag.sensor, Sensor::Pointer(pointer) if pointer.picked_up.is_some()),
        )
    }

    pub(super) fn keeps_focus(&self, handle: u64) -> bool {
        self.drag.is_some_and(|drag| drag.handle == handle)
            || self.landing.is_some_and(|landing| landing.handle == handle)
    }

    fn conceals(&self, group: u64, key: u64) -> bool {
        (self.grabbing()
            && self.drag.is_some_and(|drag| {
                let origin = if drag.group.insertion_indicator {
                    drag.group.key
                } else {
                    drag.column()
                };
                origin == group && drag.source == key
            }))
            || self.landing.is_some_and(|landing| {
                (landing.group.key == group || landing.destination == group)
                    && landing.source == key
            })
    }

    pub(super) fn placeholder(
        &mut self,
        node: &Node,
        area: Rect,
        clip: Rect,
        canvas: &mut dyn Canvas,
    ) -> bool {
        let Some(Role::Item { group, .. }) = node.sortable.as_deref() else {
            return false;
        };
        if !self.conceals(*group, node.key) {
            return false;
        }
        // For items in separate layout parents the destination is painted as an overlay.
        let across_parents = self.drag.is_some_and(|drag| {
            !drag.group.insertion_indicator && drag.transfer.is_none() && drag.over != drag.source
        }) && !self.slot_keys.contains_key(&node.key);
        if !across_parents && area.intersection(clip).visible() {
            self.paint_gap(
                area,
                clip,
                node.style.theme.unwrap_or_default(),
                node.style.radius.max(5.0),
                canvas,
            );
        }
        true
    }

    pub(super) fn record_presentation(&mut self, node: &Node, area: Rect) {
        if let Some(item) = self.items.last_mut()
            && item.key == node.key
            && matches!(node.sortable.as_deref(), Some(Role::Item { .. }))
        {
            item.presented = area;
        }
    }

    fn paint_gap(
        &mut self,
        area: Rect,
        clip: Rect,
        theme: Theme,
        radius: f32,
        canvas: &mut dyn Canvas,
    ) {
        canvas.push_clip(clip);
        if let Some(view) = self
            .copies
            .as_mut()
            .and_then(|copies| copies.placeholder.as_mut())
        {
            view.paint(area, Pose::IDENTITY, canvas);
        } else {
            dashed(area, theme, radius, canvas);
        }
        canvas.pop_clip();
    }

    fn item(&self, group: u64, key: u64) -> Option<Item> {
        self.items
            .iter()
            .find(|item| item.group == group && item.key == key)
            .copied()
    }

    fn slot_key(&self, key: u64) -> u64 {
        self.slot_keys.get(&key).copied().unwrap_or(key)
    }

    fn target(&self, drag: Drag, point: Point, movement: Point) -> u64 {
        let Some(group) = self
            .group(drag)
            .filter(|group| group.visible.contains(point))
        else {
            return drag.over;
        };
        let Some(hit) = self
            .items
            .iter()
            .rev()
            .find(|item| item.group == group.config.key && item.visible.contains(point))
        else {
            return drag.over;
        };
        let candidate = self.slot_key(hit.key);
        if !self
            .item(hit.group, candidate)
            .is_some_and(|item| item.enabled)
        {
            return drag.over;
        }
        if let Some(gap) = self
            .item(hit.group, drag.source)
            .filter(|_| drag.over != drag.source && self.slot_keys.contains_key(&drag.source))
        {
            // Reflow can move a differently sized neighbor under a stationary
            // cursor. Change slots only when the cursor moves towards that slot.
            let direction = center(hit.area).delta(center(gap.area));
            if movement.x * direction.x + movement.y * direction.y < 0.0 {
                return drag.over;
            }
        }
        candidate
    }

    fn group(&self, drag: Drag) -> Option<Group> {
        self.groups
            .get(&drag.group.key)
            .filter(|group| group.config == drag.group)
            .copied()
    }

    fn column_at(&self, drag: Drag, point: Point) -> Option<Group> {
        if drag.group.board == 0 {
            return self
                .group(drag)
                .filter(|group| group.visible.contains(point));
        }
        self.groups
            .values()
            .copied()
            .find(|group| group.config.board == drag.group.board && group.visible.contains(point))
    }

    fn retarget(&self, drag: &mut Drag, point: Point, movement: Point) {
        let Some(group) = self.column_at(*drag, point) else {
            return;
        };
        if group.config.key == drag.group.key {
            drag.transfer = None;
            drag.over = self.target(*drag, point, movement);
        } else {
            self.aim_column(drag, group.config, point);
        }
    }

    fn aim_column(&self, drag: &mut Drag, column: Sortable, point: Point) {
        let main = |point: Point| {
            if column.layout == Layout::Horizontal {
                point.x
            } else {
                point.y
            }
        };
        let before = self
            .items
            .iter()
            .filter(|item| {
                item.group == column.key
                    && item.key != drag.source
                    && item.enabled
                    && main(center(item.area)) > main(point)
            })
            .min_by(|a, b| main(center(a.area)).total_cmp(&main(center(b.area))))
            .map(|item| item.key);
        drag.over = drag.source;
        drag.transfer = Some(Transfer::new(
            drag.group.key,
            drag.source,
            column.key,
            before,
        ));
    }

    fn paint_insertion(&self, drag: Drag, canvas: &mut dyn Canvas) {
        let Some(group) = self.groups.get(&drag.column()) else {
            return;
        };
        let horizontal = group.config.layout == Layout::Horizontal;
        let main = |r: Rect| if horizontal { r.x } else { r.y };
        let end = |r: Rect| main(r) + if horizontal { r.width } else { r.height };
        let (at, item) = if let Some(transfer) = drag.transfer {
            if let Some(before) = transfer.before {
                let Some(item) = self.item(group.config.key, before) else {
                    return;
                };
                (main(item.area), Some(item))
            } else {
                let item = self
                    .items
                    .iter()
                    .filter(|item| item.group == group.config.key && item.enabled)
                    .max_by(|a, b| main(a.area).total_cmp(&main(b.area)))
                    .copied();
                (
                    item.map_or(main(group.visible), |item| end(item.area)),
                    item,
                )
            }
        } else {
            if drag.over == drag.source {
                return;
            }
            let Some(from) = self.item(group.config.key, drag.source) else {
                return;
            };
            let Some(to) = self.item(group.config.key, drag.over) else {
                return;
            };
            let at = if main(to.area) > main(from.area) && group.config.mode == dnd::Mode::Move {
                end(to.area)
            } else {
                main(to.area)
            };
            (at, Some(to))
        };
        let bounds = group.visible;
        let at = at.clamp(
            main(bounds) + 1.0,
            end(bounds).max(main(bounds) + 2.0) - 1.0,
        );
        let marker = if horizontal {
            Rect::new(at - 1.0, bounds.y, 2.0, bounds.height)
        } else {
            Rect::new(bounds.x, at - 1.0, bounds.width, 2.0)
        };
        canvas.push_clip(bounds);
        canvas.fill(
            marker,
            ColorRole::Accent.resolve(item.map_or_default(|item| item.theme)),
            1.0,
        );
        canvas.pop_clip();
    }

    fn board_arrow(&self, drag: &mut Drag, key: Key) -> bool {
        if drag.group.board == 0 {
            return false;
        }
        if matches!(key, Key::Left | Key::Right) && drag.group.layout != Layout::Horizontal {
            let Some(group) = self.groups.get(&drag.column()) else {
                return true;
            };
            let at = center(group.visible);
            let sign = if key == Key::Left { -1.0 } else { 1.0 };
            let next = self
                .groups
                .values()
                .filter_map(|group| {
                    let distance = (center(group.visible).x - at.x) * sign;
                    (group.config.board == drag.group.board && distance > 1.0)
                        .then_some((distance, group.config))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, column)) = next {
                if column.key == drag.group.key {
                    drag.transfer = None;
                } else {
                    let point = self
                        .item(drag.column(), drag.source)
                        .map_or(at, |item| center(item.area));
                    self.aim_column(drag, column, point);
                }
            }
            return true;
        }
        if let Some(change) = &mut drag.transfer {
            let items: Vec<_> = self
                .items
                .iter()
                .filter(|item| {
                    item.group == change.destination && item.key != change.item && item.enabled
                })
                .map(|item| item.key)
                .collect();
            let index = items
                .iter()
                .position(|&item| Some(item) == change.before)
                .unwrap_or(items.len());
            let index = if key == Key::Up {
                index.saturating_sub(1)
            } else {
                index + 1
            };
            change.before = items.get(index).copied();
            return true;
        }
        false
    }

    fn finish(
        &mut self,
        drag: Drag,
        accepted: bool,
        now: u64,
        reduced: bool,
        response: &mut UiResponse,
    ) {
        let action = if !accepted {
            None
        } else if let Some(change) = drag.transfer {
            self.groups.get(&change.destination).and_then(|group| {
                let valid = change.before.is_none_or(|key| {
                    self.item(change.destination, key)
                        .is_some_and(|item| item.enabled)
                });
                valid
                    .then(|| {
                        drag.group
                            .transferred(drag.source, group.config, change.before)
                    })
                    .flatten()
            })
        } else if self.group(drag).is_some()
            && self
                .item(drag.group.key, drag.over)
                .is_some_and(|item| item.enabled)
        {
            drag.group.dropped(drag.source, drag.over)
        } else {
            None
        };
        let destination = if action.is_some() {
            drag.column()
        } else {
            drag.group.key
        };
        response.actions.extend(action);
        self.drag = None;
        self.scrolled = None;
        if let Sensor::Pointer(pointer) = drag.sensor
            && pointer.picked_up.is_some()
            && !reduced
            && drag.group.drop.duration != 0
        {
            self.landing = Some(Landing {
                group: drag.group,
                source: drag.source,
                destination,
                handle: drag.handle,
                from: pointer.frame(),
                pose: pointer.pose(drag.group, now, reduced),
                started: now,
            });
        } else {
            self.copies = None;
        }
        response.redraw = true;
    }

    fn handle(&self, hit: &Hit) -> Option<(Group, Item)> {
        let (group, item) = hit.sort_handle?;
        let group = *self.groups.get(&group)?;
        let item = self
            .item(group.config.key, item)
            .filter(|item| item.enabled)?;
        Some((group, item))
    }

    fn next_item(&self, drag: Drag, key: Key) -> Option<Item> {
        let current = if self.slot_keys.contains_key(&drag.source) {
            drag.source
        } else {
            drag.over
        };
        let from = self.item(drag.group.key, current)?;
        let horizontal = matches!(key, Key::Left | Key::Right);
        let sign = if matches!(key, Key::Left | Key::Up) {
            -1.0
        } else {
            1.0
        };
        match drag.group.layout {
            Layout::Horizontal if !horizontal => return None,
            Layout::Vertical if horizontal => return None,
            _ => {}
        }
        let at = center(from.area);
        self.items
            .iter()
            .filter(|item| item.group == from.group && item.key != from.key)
            .filter_map(|item| {
                let slot = self.item(item.group, self.slot_key(item.key))?;
                let delta = center(item.area).delta(at);
                let (along, cross) = if horizontal {
                    (delta.x, delta.y)
                } else {
                    (delta.y, delta.x)
                };
                (slot.enabled && along * sign > 1.0)
                    .then_some((along * along + 4.0 * cross * cross, *item))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, item)| item)
    }
}

fn center(r: Rect) -> Point {
    Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0)
}

impl Ui {
    pub(super) fn sort_pointer(&mut self, event: PointerEvent, response: &mut UiResponse) -> bool {
        if let Some(mut drag) = self.sortable.drag
            && let Sensor::Pointer(mut pointer) = drag.sensor
        {
            if pointer.id != event.id {
                return true;
            }
            if drag.group.board == 0 && self.sortable.group(drag).is_none() {
                response.redraw |= self.sortable.cancel();
                return true;
            }
            let movement = event.position.delta(pointer.point);
            pointer.point = event.position;
            match event.phase {
                PointerPhase::Move => {
                    if pointer.picked_up.is_none()
                        && pointer.start.distance(pointer.point) >= ffcrate_dnd::DRAG_DISTANCE
                    {
                        pointer.picked_up = Some(self.now);
                    }
                    if pointer.picked_up.is_some() && movement != Point::default() {
                        self.sortable.retarget(&mut drag, pointer.point, movement);
                        response.redraw = true;
                    }
                    drag.sensor = Sensor::Pointer(pointer);
                    self.sortable.drag = Some(drag);
                }
                PointerPhase::Up | PointerPhase::Cancel => {
                    let accepted = event.phase == PointerPhase::Up
                        && pointer.picked_up.is_some()
                        && self.sortable.column_at(drag, pointer.point).is_some();
                    if accepted
                        && (movement != Point::default()
                            || self
                                .sortable
                                .column_at(drag, pointer.point)
                                .is_some_and(|group| group.config.key != drag.column()))
                    {
                        self.sortable.retarget(&mut drag, pointer.point, movement);
                    }
                    drag.sensor = Sensor::Pointer(pointer);
                    self.focus = Some(drag.handle);
                    self.sortable.finish(
                        drag,
                        accepted,
                        self.now,
                        self.visuals.animations.reduced,
                        response,
                    );
                }
                PointerPhase::Down => {}
            }
            return true;
        }
        if event.phase != PointerPhase::Down {
            return false;
        }
        response.redraw |= self.sortable.cancel();
        if self.capture.is_some() || self.scrollbar_drag.is_some() {
            return false;
        }
        let Some(hit) = self.hit_at(event.position) else {
            return false;
        };
        let Some((group, item)) = self.sortable.handle(hit) else {
            return false;
        };
        let handle = hit.key;
        self.focus = Some(handle);
        self.sortable.drag = Some(Drag {
            group: group.config,
            source: item.key,
            handle,
            over: item.key,
            transfer: None,
            sensor: Sensor::Pointer(Pointer {
                id: event.id,
                start: event.position,
                point: event.position,
                origin: item.area,
                picked_up: None,
            }),
        });
        response.redraw = true;
        true
    }

    pub(super) fn sort_key(
        &mut self,
        key: Key,
        modifiers: Modifiers,
        response: &mut UiResponse,
    ) -> bool {
        if let Some(mut drag) = self.sortable.drag {
            if key == Key::Escape || key == Key::Tab {
                self.sortable.finish(
                    drag,
                    false,
                    self.now,
                    self.visuals.animations.reduced,
                    response,
                );
                return key == Key::Escape;
            }
            if matches!(drag.sensor, Sensor::Keyboard) && !modifiers.shortcut {
                if matches!(key, Key::Space | Key::Enter) {
                    self.focus = Some(drag.handle);
                    self.sortable.finish(
                        drag,
                        true,
                        self.now,
                        self.visuals.animations.reduced,
                        response,
                    );
                    return true;
                }
                if matches!(key, Key::Left | Key::Right | Key::Up | Key::Down) {
                    if self.sortable.board_arrow(&mut drag, key) {
                        self.sortable.drag = Some(drag);
                        response.redraw = true;
                    } else if let Some(item) = self.sortable.next_item(drag, key) {
                        drag.over = self.sortable.slot_key(item.key);
                        self.sortable.drag = Some(drag);
                        self.reveal_sort_item(item);
                        response.redraw = true;
                    }
                    return true;
                }
            }
            return false;
        }
        if modifiers.shortcut || !matches!(key, Key::Space | Key::Enter) {
            return false;
        }
        let Some(focus) = self.focus else {
            return false;
        };
        let Some(hit) = self.hits[self.layers.focus_floor()..]
            .iter()
            .find(|hit| hit.key == focus)
        else {
            return false;
        };
        let Some((group, item)) = self.sortable.handle(hit) else {
            return false;
        };
        self.sortable.landing = None;
        self.sortable.copies = None;
        self.sortable.drag = Some(Drag {
            group: group.config,
            source: item.key,
            handle: focus,
            over: item.key,
            transfer: None,
            sensor: Sensor::Keyboard,
        });
        response.redraw = true;
        true
    }

    fn reveal_sort_item(&mut self, item: Item) {
        let Some(scroll) = self
            .sortable
            .groups
            .get(&item.group)
            .and_then(|group| group.scroll)
        else {
            return;
        };
        let Some(hit) = self
            .hits
            .iter()
            .find(|hit| hit.key == scroll && hit.max_scroll > 0.0)
        else {
            return;
        };
        let area = hit.area.intersection(hit.clip);
        let (axis, bounds, sign) = hit.scroll_geometry();
        let (start, end, visible_start, visible_end) = match axis {
            Axis::Vertical => (
                item.area.y,
                item.area.y + item.area.height,
                area.y,
                area.y + area.height,
            ),
            Axis::Horizontal => (
                item.area.x,
                item.area.x + item.area.width,
                area.x,
                area.x + area.width,
            ),
        };
        let advance = if start < visible_start {
            start - visible_start
        } else {
            (end - visible_end).max(0.0)
        };
        if advance != 0.0 {
            self.scroll
                .entry(scroll)
                .or_default()
                .shift(advance * sign, bounds, self.now);
        }
    }

    pub(super) fn tick_sort_scroll(&mut self, elapsed: u64) -> bool {
        let Some(drag) = self.sortable.drag else {
            return false;
        };
        let Sensor::Pointer(pointer) = drag.sensor else {
            return false;
        };
        if pointer.picked_up.is_none() {
            return false;
        }
        let Some(scroll) = self
            .sortable
            .groups
            .get(&drag.column())
            .and_then(|group| group.scroll)
        else {
            return false;
        };
        let Some(hit) = self
            .hits
            .iter()
            .find(|hit| hit.key == scroll && hit.max_scroll > 0.0)
        else {
            return false;
        };
        let bounds = hit.area.intersection(hit.clip);
        if !bounds.contains(pointer.point) {
            return false;
        }
        let (axis, scroll_bounds, sign) = hit.scroll_geometry();
        let (at, start, length) = match axis {
            Axis::Vertical => (pointer.point.y, bounds.y, bounds.height),
            Axis::Horizontal => (pointer.point.x, bounds.x, bounds.width),
        };
        let delta =
            ffcrate_dnd::edge_velocity(at, start, start + length) * elapsed.min(32) as f32 / 1000.0;
        let moved = delta != 0.0
            && self
                .scroll
                .entry(scroll)
                .or_default()
                .shift(delta * sign, scroll_bounds, self.now);
        if moved {
            self.sortable.scrolled = Some(match axis {
                Axis::Vertical => Point::new(0.0, delta),
                Axis::Horizontal => Point::new(delta, 0.0),
            });
        }
        moved
    }

    pub(super) fn paint_sort_overlay(&mut self, canvas: &mut dyn Canvas) {
        if let Some(landing) = self.sortable.landing {
            let Some(item) = self
                .sortable
                .item(landing.destination, landing.source)
                .or_else(|| self.sortable.item(landing.group.key, landing.source))
            else {
                self.sortable.cancel();
                return;
            };
            let animation = landing.group.drop;
            let phase = progress(self.now, landing.started, animation.duration);
            let eased = animation.easing.sample(phase);
            let mix = |a: f32, b: f32| a + (b - a) * eased;
            let from = landing.from;
            let to = item.presented;
            let area = Rect::new(
                mix(from.x, to.x),
                mix(from.y, to.y) - animation.arc * 4.0 * phase * (1.0 - phase),
                mix(from.width, to.width).max(0.0),
                mix(from.height, to.height).max(0.0),
            );
            if let Some(copies) = &mut self.sortable.copies {
                copies.overlay.paint(
                    area,
                    landing.pose.blend(Pose::IDENTITY, eased.clamp(0.0, 1.0)),
                    canvas,
                );
            }
            self.sortable.needs_frame = true;
            return;
        }
        let Some(mut drag) = self.sortable.drag else {
            return;
        };
        if drag.group.board == 0 && self.sortable.group(drag).is_none() {
            self.sortable.cancel();
            return;
        }
        if drag.group.insertion_indicator {
            self.sortable.paint_insertion(drag, canvas);
        }
        match drag.sensor {
            Sensor::Pointer(
                pointer @ Pointer {
                    picked_up: Some(started),
                    ..
                },
            ) => {
                if let Some(movement) = self.sortable.scrolled.take() {
                    let previous = (drag.over, drag.transfer);
                    self.sortable.retarget(&mut drag, pointer.point, movement);
                    if previous != (drag.over, drag.transfer) {
                        self.sortable.drag = Some(drag);
                        self.sortable.needs_frame = true;
                    }
                }
                if !drag.group.insertion_indicator
                    && drag.transfer.is_none()
                    && drag.over != drag.source
                    && !self.sortable.slot_keys.contains_key(&drag.source)
                    && let Some(item) = self.sortable.item(drag.group.key, drag.over)
                    && let Some(source) = self.sortable.item(drag.group.key, drag.source)
                {
                    let area = Rect::new(
                        item.area.x,
                        item.area.y,
                        source.area.width,
                        source.area.height,
                    );
                    self.sortable.paint_gap(
                        area,
                        item.visible,
                        source.theme,
                        source.radius,
                        canvas,
                    );
                }
                let reduced = self.visuals.animations.reduced;
                if let Some(copies) = &mut self.sortable.copies {
                    copies.overlay.paint(
                        pointer.frame(),
                        pointer.pose(drag.group, self.now, reduced),
                        canvas,
                    );
                }
                self.sortable.needs_frame |=
                    !reduced && progress(self.now, started, drag.group.pickup.duration) < 1.0;
            }
            Sensor::Keyboard
                if !drag.group.insertion_indicator
                    || (drag.transfer.is_none() && drag.over == drag.source) =>
            {
                let key = if drag.transfer.is_some()
                    || self.sortable.slot_keys.contains_key(&drag.source)
                {
                    drag.source
                } else {
                    drag.over
                };
                if let Some(item) = self.sortable.item(drag.column(), key) {
                    canvas.push_clip(item.visible);
                    paint_outline(
                        item.area,
                        ColorRole::Accent.resolve(item.theme),
                        item.radius,
                        canvas,
                    );
                    canvas.pop_clip();
                }
            }
            _ => {}
        }
    }
}

fn dashed(area: Rect, theme: Theme, radius: f32, canvas: &mut dyn Canvas) {
    let ink = ColorRole::Accent.resolve(theme);
    let mut tint = ink;
    tint.a = 20;
    canvas.fill(area, tint, radius);
    let path = super::rounded_outline(area.inset(Edges::all(1.0)), (radius - 1.0).max(0.0));
    let mut phase = 0.0_f32;
    const DASH: f32 = 5.0;
    const PERIOD: f32 = 9.0;
    for edge in path.windows(2) {
        let from = edge[0];
        let delta = edge[1].delta(from);
        let length = edge[1].distance(from);
        if !length.is_finite() || length <= 0.0 {
            continue;
        }
        let at = |distance: f32| {
            Point::new(
                from.x + delta.x * distance / length,
                from.y + delta.y * distance / length,
            )
        };
        let mut start = -phase;
        while start < length {
            let a = start.max(0.0);
            let b = (start + DASH).min(length);
            if b > a {
                canvas.stroke_path(&[at(a), at(b)], 1.0, ink);
            }
            start += PERIOD;
        }
        phase = (phase + length) % PERIOD;
    }
}
