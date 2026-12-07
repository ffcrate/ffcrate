//! Sort custom views by dragging a handle inside a keyed collection.

use alloc::{boxed::Box, format, string::String, vec::Vec};

use crate::{Action, ActionKind, Cursor, Easing, LayoutPreset, LayoutTransition, Node, Pose};
pub use ffcrate_dnd::{Mode, Reorder, ReorderError, Transfer};

pub(crate) const BOARD_MIN_HEIGHT: f32 = 56.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    #[default]
    Vertical,
    Horizontal,
    Grid,
}

/// Where a sortable item's view is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemPlacement {
    Inline,
    Placeholder,
    Overlay,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickupAnimation {
    pub(crate) pose: Pose,
    pub(crate) duration: u32,
    pub(crate) easing: Easing,
}

impl PickupAnimation {
    pub const fn lift() -> Self {
        Self::custom(
            Pose {
                scale: crate::Point::new(1.04, 1.04),
                opacity: 0.96,
                ..Pose::IDENTITY
            },
            150,
            Easing::EaseOut,
        )
    }

    pub fn tilt() -> Self {
        Self::custom(
            Pose::IDENTITY.scale(1.03, 1.03).rotate(-4.0),
            190,
            Easing::EaseOut,
        )
    }

    pub fn pop() -> Self {
        Self::custom(Pose::IDENTITY.scale(1.10, 1.10), 220, Easing::BackOut)
    }

    /// Animate from the inline pose to `pose` as the overlay is picked up.
    pub const fn custom(pose: Pose, duration_ms: u32, easing: Easing) -> Self {
        Self {
            pose,
            duration: duration_ms,
            easing,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropAnimation {
    pub(crate) duration: u32,
    pub(crate) easing: Easing,
    pub(crate) arc: f32,
}

impl DropAnimation {
    pub const fn glide() -> Self {
        Self::custom(240, Easing::EaseOut, 0.0)
    }

    pub const fn arc() -> Self {
        Self::custom(310, Easing::EaseInOut, 28.0)
    }

    pub const fn snap() -> Self {
        Self::custom(280, Easing::BackOut, 0.0)
    }

    /// `arc_height` offsets the midpoint of the flight upward in logical pixels.
    /// Every curve ends at the item's current inline frame.
    pub const fn custom(duration_ms: u32, easing: Easing, arc_height: f32) -> Self {
        Self {
            duration: duration_ms,
            easing,
            arc: if arc_height.is_finite() {
                arc_height
            } else {
                0.0
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sortable {
    pub(crate) key: u64,
    pub(crate) action: u64,
    pub(crate) mode: Mode,
    pub(crate) layout: Layout,
    pub(crate) pickup: PickupAnimation,
    pub(crate) drop: DropAnimation,
    pub(crate) reflow_duration: u32,
    pub(crate) reflow_easing: Easing,
    pub(crate) board: u64,
    pub(crate) insertion_indicator: bool,
}

impl Sortable {
    /// Use stable nonzero keys for the collection, its items and their handles.
    /// `on_reorder` receives a single `ActionKind::Reorder` on a valid drop.
    pub const fn new(key: u64, on_reorder: u64, mode: Mode) -> Self {
        Self {
            key,
            action: on_reorder,
            mode,
            layout: Layout::Vertical,
            pickup: PickupAnimation::lift(),
            drop: DropAnimation::glide(),
            reflow_duration: 180,
            reflow_easing: Easing::EaseOut,
            board: 0,
            insertion_indicator: false,
        }
    }

    pub const fn layout(mut self, layout: Layout) -> Self {
        self.layout = layout;
        self
    }

    pub const fn pickup_animation(mut self, animation: PickupAnimation) -> Self {
        self.pickup = animation;
        self
    }

    pub const fn drop_animation(mut self, animation: DropAnimation) -> Self {
        self.drop = animation;
        self
    }

    pub const fn reflow(mut self, duration_ms: u32, easing: Easing) -> Self {
        self.reflow_duration = duration_ms;
        self.reflow_easing = easing;
        self
    }

    /// Allow transfers between collections identified by the same nonzero board key.
    /// Within this collection, `Mode` still controls how siblings are reordered.
    pub const fn board(mut self, key: u64) -> Self {
        self.board = key;
        self
    }

    /// On canvas hosts, show an insertion marker without reflowing the
    /// collection during a drag. A drop still emits the usual reorder or transfer.
    pub const fn insertion_indicator(mut self) -> Self {
        self.insertion_indicator = true;
        self
    }

    /// Mark any row, column, grid or scroll view as a sortable collection.
    pub fn container(self, node: impl Into<Node>) -> Node {
        let mut node = node.into().key(self.key);
        node.sortable = Some(Box::new(Role::Group(self)));
        node
    }

    /// Mark a custom component as an item. Order its nodes in the same order as the data.
    /// Set `.enabled(false)` on the item to disallow starting or dropping on it.
    pub fn item(self, key: u64, node: impl Into<Node>) -> Node {
        self.attach_item(key, node.into(), None, None)
    }

    /// Supply views for all three placements. Return `None` for the default dashed
    /// placeholder or a preview of the inline view. The inline view is required.
    /// The placement callback builds scene data. Visual copies are noninteractive.
    pub fn item_with(
        self,
        key: u64,
        mut render: impl FnMut(ItemPlacement) -> Option<Node>,
    ) -> Node {
        let inline = render(ItemPlacement::Inline).expect("a sortable item needs an inline view");
        let placeholder = render(ItemPlacement::Placeholder);
        let overlay = render(ItemPlacement::Overlay);
        self.attach_item(key, inline, placeholder, overlay)
    }

    fn attach_item(
        self,
        key: u64,
        node: Node,
        placeholder: Option<Node>,
        overlay: Option<Node>,
    ) -> Node {
        let mut node = node.key(key);
        if node.layout_motion.is_none() {
            node = node.layout_transition(
                LayoutTransition::new(LayoutPreset::Linear)
                    .duration(self.reflow_duration)
                    .easing(self.reflow_easing),
            );
        }
        node.sortable = Some(Box::new(Role::Item {
            group: self.key,
            placeholder: placeholder.map(Box::new),
            overlay: overlay.map(Box::new),
        }));
        node
    }

    /// Place this pressable inside its item and give it any visual children.
    /// A dedicated handle keeps inputs, buttons and ordinary scrolling usable.
    pub fn handle(self, item: u64, key: u64, label: impl Into<String>) -> Node {
        let mut node = Node::pressable()
            .key(key)
            .accessible_name(label)
            .cursor(Cursor::Grab);
        node.sortable = Some(Box::new(Role::Handle {
            group: self.key,
            item,
        }));
        node
    }

    pub(crate) fn dropped(self, source: u64, target: u64) -> Option<Action> {
        if self.key == 0 || self.action == 0 || source == 0 || target == 0 || source == target {
            return None;
        }
        let mut action = Action::new(self.key, self.action, ActionKind::Reorder);
        action.item = Some(source);
        action.value = format!("{}:{target}", self.mode.name());
        Some(action)
    }

    pub(crate) fn transferred(
        self,
        item: u64,
        destination: Self,
        before: Option<u64>,
    ) -> Option<Action> {
        if self.key == 0
            || self.action == 0
            || self.board == 0
            || self.board != destination.board
            || destination.key == 0
            || destination.action == 0
            || self.key == destination.key
            || item == 0
            || before == Some(0)
            || before == Some(item)
        {
            return None;
        }
        let mut action = Action::new(self.key, self.action, ActionKind::Reorder);
        action.item = Some(item);
        action.value = format!("transfer:{}:{}", destination.key, before.unwrap_or(0));
        Some(action)
    }
}

impl Action {
    pub fn transfer(&self) -> Option<Transfer> {
        if self.kind != ActionKind::Reorder {
            return None;
        }
        let (column, before) = self.value.strip_prefix("transfer:")?.split_once(':')?;
        let before = before.parse().ok()?;
        Some(Transfer::new(
            self.target,
            self.item?,
            column.parse().ok()?,
            (before != 0).then_some(before),
        ))
    }

    pub fn reorder(&self) -> Option<Reorder> {
        if self.kind != ActionKind::Reorder {
            return None;
        }
        let (mode, target) = self.value.split_once(':')?;
        let mode = match mode {
            "move" => Mode::Move,
            "swap" => Mode::Swap,
            _ => return None,
        };
        Some(Reorder::new(self.item?, target.parse().ok()?, mode))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Role {
    Group(Sortable),
    Item {
        group: u64,
        placeholder: Option<Box<Node>>,
        overlay: Option<Box<Node>>,
    },
    Handle {
        group: u64,
        item: u64,
    },
}

/// A temporary permutation for the layout engine. Other siblings keep their slots.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Projection {
    pub(crate) group: u64,
    pub(crate) change: Reorder,
}

impl Projection {
    pub(crate) fn order(self, children: &[Node]) -> Option<Vec<usize>> {
        let owns = |node: &Node| matches!(node.sortable.as_deref(), Some(Role::Item { group, .. }) if *group == self.group);
        let has = |key| children.iter().any(|node| node.key == key && owns(node));
        if !has(self.change.source) || !has(self.change.target) {
            return None;
        }
        let slots: Vec<_> = (0..children.len())
            .filter(|&i| owns(&children[i]))
            .collect();
        let mut sorted = slots.clone();
        if self.change.apply(&mut sorted, |&i| children[i].key) != Ok(true) {
            return None;
        }
        let mut order: Vec<_> = (0..children.len()).collect();
        for (slot, index) in slots.into_iter().zip(sorted) {
            order[slot] = index;
        }
        Some(order)
    }
}

/// Check a mounted group against its current model tree, including clipped items.
pub(crate) fn mounted_item(root: &Node, group: Sortable, item: u64) -> bool {
    fn find(node: &Node, group: Sortable, inside: bool, item: u64) -> bool {
        if node.inert || !node.enabled && node.sortable.is_some() {
            return false;
        }
        let inside = match node.sortable.as_deref() {
            Some(Role::Group(current)) => *current == group,
            Some(Role::Item { group: owner, .. })
                if inside && *owner == group.key && node.key == item =>
            {
                return true;
            }
            _ => inside,
        };
        node.children
            .iter()
            .any(|child| find(child, group, inside, item))
    }
    find(root, group, false, item)
}

pub(crate) fn mounted_group(root: &Node, key: u64) -> Option<Sortable> {
    if root.inert {
        return None;
    }
    if let Some(Role::Group(group)) = root.sortable.as_deref()
        && group.key == key
        && root.enabled
        && group.action != 0
    {
        return Some(*group);
    }
    root.children
        .iter()
        .find_map(|child| mounted_group(child, key))
}

/// Stage a transfer in the paint tree while the application still owns the model order.
pub(crate) fn project_transfer(root: &Node, change: Transfer) -> Option<Node> {
    fn take(node: &mut Node, change: Transfer) -> Option<Node> {
        if let Some(i) = node.children.iter().position(|child| {
            child.key == change.item && matches!(child.sortable.as_deref(), Some(Role::Item { group, .. }) if *group == change.source)
        }) {
            return Some(node.children.remove(i));
        }
        node.children
            .iter_mut()
            .find_map(|child| take(child, change))
    }
    fn find(node: &mut Node, key: u64) -> Option<&mut Node> {
        if matches!(node.sortable.as_deref(), Some(Role::Group(group)) if group.key == key) {
            return Some(node);
        }
        node.children.iter_mut().find_map(|child| find(child, key))
    }
    fn insert(node: &mut Node, before: u64, item: &mut Option<Node>) -> bool {
        if let Some(index) = node.children.iter().position(|node| node.key == before) {
            node.children.insert(index, item.take().unwrap());
            return true;
        }
        node.children
            .iter_mut()
            .any(|child| insert(child, before, item))
    }
    let mut view = root.clone();
    let mut item = take(&mut view, change)?;
    if let Some(Role::Item { group, .. }) = item.sortable.as_deref_mut() {
        *group = change.destination;
    }
    let destination = find(&mut view, change.destination)?;
    if let Some(before) = change.before {
        if !insert(destination, before, &mut Some(item)) {
            return None;
        }
    } else {
        destination.children.push(item);
    }
    Some(view)
}
