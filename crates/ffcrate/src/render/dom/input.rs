use alloc::{
    collections::{BTreeMap, BTreeSet},
    vec::Vec,
};

use crate::{
    Action, FileDialog, Gesture, GestureBinding, GestureConfig, GestureDetector, GestureEvent,
    Node, NodeKind, PointerEvent,
    dnd::{Role, Sortable},
    input::{gesture_action, pointer_action},
};

#[derive(Default)]
pub(super) struct Inputs {
    gestures: BTreeMap<u64, Target>,
    pub(super) lists: BTreeSet<u64>,
    pub(super) file_drops: BTreeMap<u64, (u64, FileDialog)>,
    sort_groups: BTreeMap<u64, Sortable>,
    sort_items: BTreeSet<(u64, u64)>,
    sort_sources: BTreeSet<(u64, u64)>,
}

struct Target {
    flags: Gesture,
    config: Option<GestureConfig>,
    bindings: Vec<GestureBinding>,
    action: u64,
    item: Option<u64>,
    raw: u64,
    inside: bool,
    detector: GestureDetector,
}

impl Target {
    fn event(&self, key: u64, event: GestureEvent) -> Option<Action> {
        gesture_action(key, self.action, self.item, &self.bindings, event)
    }
}

impl Inputs {
    pub(super) fn refresh(&mut self, root: &Node) {
        let mut previous = core::mem::take(&mut self.gestures);
        self.lists.clear();
        self.file_drops.clear();
        self.sort_groups.clear();
        self.sort_items.clear();
        self.sort_sources.clear();
        visit(root, (0, 0), &mut |node, (group, item)| {
            match node.sortable.as_deref() {
                Some(Role::Group(config)) if group != 0 => {
                    self.sort_groups.insert(group, *config);
                }
                Some(Role::Item { .. }) if item != 0 => {
                    self.sort_items.insert((group, item));
                }
                Some(Role::Handle {
                    group: owner,
                    item: source,
                }) if node.enabled
                    && node.key != 0
                    && *owner == group
                    && *source == item
                    && item != 0 =>
                {
                    self.sort_sources.insert((group, item));
                }
                _ => {}
            }
            if node.enabled
                && node.action != 0
                && let Some(dialog) = &node.file_drop
            {
                self.file_drops
                    .insert(node.key, (node.action, (**dialog).clone()));
            }
            if matches!(node.kind, NodeKind::FlashList | NodeKind::VirtualRows) && node.key != 0 {
                self.lists.insert(node.key);
            }
            if captures(node) {
                let mut target = previous
                    .remove(&node.key)
                    .filter(|track| {
                        track.flags == node.gestures && track.config == node.gesture_config
                    })
                    .unwrap_or_else(|| Target {
                        flags: node.gestures,
                        config: node.gesture_config,
                        bindings: Vec::new(),
                        action: 0,
                        item: None,
                        raw: 0,
                        detector: GestureDetector::configured(
                            node.gestures,
                            node.gesture_config.unwrap_or_default(),
                        ),
                        inside: false,
                    });
                target.bindings.clone_from(&node.gesture_bindings);
                target.action = node.action;
                target.item = node.action_item;
                target.raw = node.pointer_action;
                self.gestures.insert(node.key, target);
            }
        });
    }

    pub(super) fn reorder(&self, group: u64, source: u64, target: u64) -> Option<Action> {
        let config = self.sort_groups.get(&group)?;
        if !self.sort_sources.contains(&(group, source))
            || !self.sort_items.contains(&(group, target))
        {
            return None;
        }
        config.dropped(source, target)
    }

    pub(super) fn transfer(&self, change: crate::dnd::Transfer) -> Option<Action> {
        let source = self.sort_groups.get(&change.source)?;
        let destination = *self.sort_groups.get(&change.destination)?;
        if !self.sort_sources.contains(&(change.source, change.item))
            || self.sort_items.contains(&(change.destination, change.item))
            || change
                .before
                .is_some_and(|item| !self.sort_items.contains(&(change.destination, item)))
        {
            return None;
        }
        source.transferred(change.item, destination, change.before)
    }

    pub(super) fn pointer(&mut self, key: u64, event: PointerEvent, inside: bool) -> Vec<Action> {
        let Some(target) = self.gestures.get_mut(&key) else {
            return Vec::new();
        };
        target.inside = inside;
        let events = target.detector.pointer(event, inside);
        (target.raw != 0)
            .then(|| pointer_action(key, target.raw, event))
            .into_iter()
            .chain(
                events
                    .into_iter()
                    .filter_map(|event| target.event(key, event)),
            )
            .collect()
    }

    pub(super) fn hover(&mut self, key: u64, event: GestureEvent) -> Option<Action> {
        let target = self.gestures.get(&key)?;
        target
            .flags
            .contains(event.gesture)
            .then(|| target.event(key, event))
            .flatten()
    }

    pub(super) fn tick(&mut self, now: u64) -> Vec<Action> {
        self.gestures
            .iter_mut()
            .filter_map(|(&key, target)| {
                let event = target.detector.tick(now, target.inside)?;
                target.event(key, event)
            })
            .collect()
    }
}

pub(super) fn captures(node: &Node) -> bool {
    node.enabled
        && node.key != 0
        && (node.pointer_action != 0
            || !node.gesture_bindings.is_empty()
            || node.kind == NodeKind::GestureDetector
            || node.gesture_config.is_some()
            || (node.gestures != Gesture::NONE && node.gestures != Gesture::TAP))
}

fn visit(node: &Node, scope: (u64, u64), callback: &mut impl FnMut(&Node, (u64, u64))) {
    if node.inert {
        return;
    }
    let scope = match node.sortable.as_deref() {
        Some(Role::Group(config)) => (
            if node.enabled && config.action != 0 {
                config.key
            } else {
                0
            },
            0,
        ),
        Some(Role::Item { group, .. }) => (
            scope.0,
            if node.enabled && *group == scope.0 && scope.0 != 0 {
                node.key
            } else {
                0
            },
        ),
        _ => scope,
    };
    callback(node, scope);
    for child in &node.children {
        visit(child, scope, callback);
    }
}
