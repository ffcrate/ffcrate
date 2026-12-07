use alloc::{collections::BTreeSet, string::String, vec::Vec};

use crate::{ColorRole, Node, Point, Rect, Size, Theme};

/// Identifies one mounted subtree across physical parents in the same window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GlobalId(pub(crate) u64);

impl GlobalId {
    pub const fn new(key: u64) -> Self {
        assert!(key != 0, "GlobalId must be nonzero");
        Self(key)
    }

    pub const fn key(self) -> u64 {
        self.0
    }

    pub(crate) fn path(self) -> u64 {
        self.0.rotate_left(23) ^ 0x517c_c1b7_2722_0a95
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Placement {
    Center,
    Below,
    Above,
    Right,
    Left,
    TopStart,
    TopCenter,
    TopEnd,
    BottomStart,
    BottomCenter,
    BottomEnd,
    Fill,
    /// Center the panel flush against the visible viewport's bottom edge.
    BottomDock,
}

impl Placement {
    /// Position inside the viewport, flipping across the anchor if there is more
    /// room on the opposite side.
    pub fn position(self, viewport: Size, anchor: Rect, panel: Size) -> Point {
        match self {
            Self::Fill => return Point::default(),
            Self::BottomDock => {
                return Point::new(
                    ((viewport.width - panel.width) * 0.5).max(0.0),
                    (viewport.height - panel.height).max(0.0),
                );
            }
            _ => {}
        }
        let margin = 8.0_f32.min(viewport.width.min(viewport.height) / 2.0);
        let center = Point::new(
            (viewport.width - panel.width) / 2.0,
            (viewport.height - panel.height) / 2.0,
        );
        let bottom = anchor.y + anchor.height;
        let right = anchor.x + anchor.width;
        let below = viewport.height - bottom - margin;
        let above = anchor.y - margin;
        let after = viewport.width - right - margin;
        let before = anchor.x - margin;
        let gap = 7.0;
        let size_y = panel.height + gap;
        let size_x = panel.width + gap;
        let placement = match self {
            Self::Below if below < size_y && above > below => Self::Above,
            Self::Above if above < size_y && below > above => Self::Below,
            Self::Right if after < size_x && before > after => Self::Left,
            Self::Left if before < size_x && after > before => Self::Right,
            placement => placement,
        };
        let point = match placement {
            Self::Center | Self::Fill | Self::BottomDock => center,
            Self::TopStart => Point::new(margin, margin),
            Self::TopCenter => Point::new(center.x, margin),
            Self::TopEnd => Point::new(viewport.width - panel.width - margin, margin),
            Self::BottomStart => Point::new(margin, viewport.height - panel.height - margin),
            Self::BottomCenter => Point::new(center.x, viewport.height - panel.height - margin),
            Self::BottomEnd => Point::new(
                viewport.width - panel.width - margin,
                viewport.height - panel.height - margin,
            ),
            Self::Below => Point::new(anchor.x, bottom + gap),
            Self::Above => Point::new(anchor.x, anchor.y - size_y),
            Self::Right => Point::new(right + gap, anchor.y),
            Self::Left => Point::new(anchor.x - size_x, anchor.y),
        };
        Point::new(
            point
                .x
                .clamp(margin, (viewport.width - panel.width - margin).max(margin)),
            point.y.clamp(
                margin,
                (viewport.height - panel.height - margin).max(margin),
            ),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayerKind {
    Portal,
    Popup,
    Popover,
    Dialog,
    Tooltip,
    Toast,
}

impl LayerKind {
    pub(crate) fn dismiss_surface(self) -> bool {
        !matches!(self, Self::Tooltip | Self::Toast)
    }
}

const DEFAULT_TOOLTIP_DELAY_MS: u32 = 350;

/// Placement and dismissal policy for a subtree attached to a window's layer host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layer {
    pub(crate) kind: LayerKind,
    pub(crate) anchor: u64,
    pub(crate) placement: Placement,
    pub(crate) dismiss: u64,
    pub(crate) outside: bool,
    pub(crate) outside_passthrough: bool,
    pub(crate) tooltip_delay_ms: u32,
    pub(crate) tooltip_hover_only: bool,
    pub(crate) tooltip_interactive: bool,
}

impl Layer {
    pub(crate) fn blocks_background_hover(self) -> bool {
        matches!(
            self.kind,
            LayerKind::Dialog | LayerKind::Popup | LayerKind::Popover
        ) || (self.kind == LayerKind::Portal
            && self.dismiss != 0
            && self.placement != Placement::BottomDock)
    }

    pub const fn centered() -> Self {
        Self {
            kind: LayerKind::Portal,
            anchor: 0,
            placement: Placement::Center,
            dismiss: 0,
            outside: false,
            outside_passthrough: false,
            tooltip_delay_ms: DEFAULT_TOOLTIP_DELAY_MS,
            tooltip_hover_only: false,
            tooltip_interactive: false,
        }
    }

    pub const fn anchored(key: u64, placement: Placement) -> Self {
        Self {
            anchor: key,
            placement,
            ..Self::centered()
        }
    }

    /// Deliver a press action from the layer when dismissed.
    pub const fn on_dismiss(mut self, action: u64) -> Self {
        self.dismiss = action;
        self
    }

    pub const fn dismiss_on_outside(mut self, enabled: bool) -> Self {
        self.outside = enabled;
        self
    }
}

/// Places an existing subtree inline or above the window. Keep the same ID and
/// root kind to retain its identity when changing the placement.
pub struct Portal(Node);

impl Portal {
    pub fn new(id: GlobalId, child: impl Into<Node>) -> Self {
        Self(child.into().global_id(id))
    }

    /// Build the subtree under its source providers with stable, window-wide hook slots.
    /// Use the same component in render and event dispatch.
    pub fn scoped(
        scope: &mut crate::hooks::Scope<'_>,
        id: GlobalId,
        child: impl FnOnce(&mut crate::hooks::Scope<'_>) -> Node,
    ) -> Self {
        Self(scope.global_child(id, child))
    }

    /// Use a source snapshot when a different branch evaluates the portal content.
    pub fn with_contexts(
        scope: &mut crate::hooks::Scope<'_>,
        id: GlobalId,
        snapshot: &crate::hooks::ContextSnapshot,
        child: impl FnOnce(&mut crate::hooks::Scope<'_>) -> Node,
    ) -> Self {
        scope.with_contexts(snapshot, |scope| Self::scoped(scope, id, child))
    }

    /// Use a layer to float the subtree, or `None` to place it inline.
    pub fn layer(mut self, layer: impl Into<Option<Layer>>) -> Self {
        self.0.layer = layer.into();
        self
    }
}

impl From<Portal> for Node {
    fn from(portal: Portal) -> Self {
        portal.0
    }
}

pub struct Popup(Portal);

impl Popup {
    pub fn new(id: GlobalId, anchor: u64, child: impl Into<Node>) -> Self {
        let mut layer = Layer::anchored(anchor, Placement::Below).dismiss_on_outside(true);
        layer.kind = LayerKind::Popup;
        Self(Portal::new(id, child).layer(layer))
    }

    pub fn placement(mut self, placement: Placement) -> Self {
        if let Some(layer) = &mut self.0.0.layer {
            layer.placement = placement;
        }
        self
    }

    pub fn on_dismiss(mut self, action: u64) -> Self {
        if let Some(layer) = &mut self.0.0.layer {
            layer.dismiss = action;
        }
        self
    }

    /// Let the outside press continue after dismissal. The dismiss action's
    /// value is `outside` for a press and empty for Escape.
    pub fn pass_through_on_outside(mut self, enabled: bool) -> Self {
        if let Some(layer) = &mut self.0.0.layer {
            layer.outside_passthrough = enabled;
        }
        self
    }
}

impl From<Popup> for Node {
    fn from(popup: Popup) -> Self {
        popup.0.into()
    }
}

pub struct Popover(Popup);

impl Popover {
    pub fn new(id: GlobalId, anchor: u64, name: impl Into<String>, child: impl Into<Node>) -> Self {
        let child = surface(child).accessible_name(name);
        let mut popup = Popup::new(id, anchor, child);
        if let Some(layer) = &mut popup.0.0.layer {
            layer.kind = LayerKind::Popover;
        }
        Self(popup)
    }

    pub fn placement(self, placement: Placement) -> Self {
        Self(self.0.placement(placement))
    }

    pub fn on_dismiss(self, action: u64) -> Self {
        Self(self.0.on_dismiss(action))
    }
}

impl From<Popover> for Node {
    fn from(popover: Popover) -> Self {
        popover.0.into()
    }
}

pub struct Dialog(Portal);

impl Dialog {
    /// Mount a custom modal panel against the bottom of the visible viewport.
    /// The host keeps the Dialog focus and outside-press behavior.
    pub fn bottom_docked(id: GlobalId, title: impl Into<String>, panel: impl Into<Node>) -> Self {
        let layer = Layer {
            kind: LayerKind::Dialog,
            placement: Placement::BottomDock,
            ..Layer::centered()
        };
        Self(Portal::new(id, panel.into().accessible_name(title)).layer(layer))
    }

    /// Cover the application's viewport with a custom panel and modal dismissal.
    pub fn cover(id: GlobalId, title: impl Into<String>, panel: impl Into<Node>) -> Self {
        let layer = Layer {
            kind: LayerKind::Dialog,
            placement: Placement::Fill,
            ..Layer::centered()
        };
        Self(Portal::new(id, panel.into().accessible_name(title)).layer(layer))
    }

    pub fn new(id: GlobalId, title: impl Into<String>, child: impl Into<Node>) -> Self {
        let title = title.into();
        let node = surface(
            Node::column()
                .gap(12.0)
                .child(
                    Node::heading(2)
                        .text(title.clone())
                        .font_size(21.0)
                        .bold(true),
                )
                .child(child),
        );
        Self::from_panel(id, title, node)
    }

    pub(crate) fn from_panel(id: GlobalId, title: String, panel: Node) -> Self {
        let layer = Layer {
            kind: LayerKind::Dialog,
            ..Layer::centered()
        };
        Self(Portal::new(id, panel.accessible_name(title)).layer(layer))
    }

    pub fn on_dismiss(mut self, action: u64) -> Self {
        if let Some(layer) = &mut self.0.0.layer {
            layer.dismiss = action;
        }
        self
    }

    pub fn dismiss_on_outside(mut self, enabled: bool) -> Self {
        if let Some(layer) = &mut self.0.0.layer {
            layer.outside = enabled;
        }
        self
    }

    /// Fit the dialog to its contents and scroll when the viewport is shorter.
    pub fn scrollable(mut self, width: f32) -> Self {
        self.0.0.kind = crate::NodeKind::ScrollView;
        self.0.0.content_padding = core::mem::take(&mut self.0.0.style.padding);
        self.0.0 = self.0.0.width(width);
        self
    }
}

impl From<Dialog> for Node {
    fn from(dialog: Dialog) -> Self {
        dialog.0.into()
    }
}

pub struct Tooltip(Portal);

impl Tooltip {
    /// The target should have an explicit key and be keyboard-focusable.
    pub fn new(id: GlobalId, anchor: u64, text: impl Into<String>) -> Self {
        let node = Node::label()
            .text(text)
            .font_size(12.0)
            .color_role(ColorRole::OnAccent)
            .background_role(ColorRole::Accent)
            .radius(6.0)
            .padding_xy(9.0, 5.0);
        Self::with_content(id, anchor, node)
    }

    /// Show custom, read-only content while the anchor is hovered or focused.
    pub fn with_content(id: GlobalId, anchor: u64, content: impl Into<Node>) -> Self {
        let layer = Layer {
            kind: LayerKind::Tooltip,
            ..Layer::anchored(anchor, Placement::Above)
        };
        Self(Portal::new(id, content).layer(layer))
    }

    /// Time the anchor must remain hovered or focused before this tooltip appears.
    /// The default is 350 milliseconds. Set it to zero for immediate display.
    pub fn delay_ms(mut self, milliseconds: u32) -> Self {
        if let Some(layer) = &mut self.0.0.layer {
            layer.tooltip_delay_ms = milliseconds;
        }
        self
    }

    /// Show only while the pointer hovers the anchor. A click dismisses the
    /// tooltip until the pointer leaves the anchor, even if it stays focused.
    pub fn hover_only(mut self) -> Self {
        if let Some(layer) = &mut self.0.0.layer {
            layer.tooltip_hover_only = true;
        }
        self
    }

    /// Keep the content open while the pointer moves from the anchor into it.
    /// Pair this with an anchor action that opens the same controls for keyboard and touch.
    pub fn interactive_on_hover(mut self) -> Self {
        if let Some(layer) = &mut self.0.0.layer {
            layer.tooltip_interactive = true;
            layer.tooltip_hover_only = true;
        }
        Self(Portal(self.0.0.pointer_boundary(true)))
    }

    pub fn placement(mut self, placement: Placement) -> Self {
        if let Some(layer) = &mut self.0.0.layer {
            layer.placement = placement;
        }
        self
    }
}

impl From<Tooltip> for Node {
    fn from(tooltip: Tooltip) -> Self {
        tooltip.0.into()
    }
}

fn surface(child: impl Into<Node>) -> Node {
    Node::column()
        .padding(16.0)
        .gap(10.0)
        .background_role(ColorRole::Surface)
        .border_role(ColorRole::Border)
        .radius(12.0)
        .child(child)
}

pub(crate) struct Entry {
    pub(crate) layer: Layer,
    pub(crate) node: Node,
    pub(crate) scope: LayerScope,
}

impl Entry {
    pub(crate) fn covered_by_modal(&self, modal: Option<u64>) -> bool {
        modal.is_some()
            && self.scope.modal != modal
            && self.layer.blocks_background_hover()
            && self.layer.kind != LayerKind::Dialog
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LayerScope {
    pub(crate) modal: Option<u64>,
    pub(crate) hover: u64,
}

impl LayerScope {
    pub(crate) fn enter(self, layer: Layer, key: u64) -> Self {
        Self {
            modal: if layer.kind == LayerKind::Dialog {
                Some(key)
            } else {
                self.modal
            },
            hover: if layer.blocks_background_hover() {
                key
            } else {
                self.hover
            },
        }
    }

    pub(crate) fn consider(&mut self, layer: Layer, scope: Self) {
        if layer.kind == LayerKind::Dialog
            || (layer.blocks_background_hover() && scope.modal == self.modal)
        {
            *self = scope;
        }
    }
}

pub(crate) struct LayerTree {
    pub(crate) body: Node,
    pub(crate) entries: Vec<Entry>,
}

impl LayerTree {
    #[cfg(feature = "web")]
    pub(crate) fn has_layers(node: &Node) -> bool {
        node.layer.is_some() || node.children.iter().any(Self::has_layers)
    }

    pub(crate) fn split(node: &Node) -> Self {
        let mut entries = Vec::new();
        let mut used = BTreeSet::new();
        let body = extract(
            node.clone(),
            Theme::Dark,
            LayerScope::default(),
            #[cfg(feature = "i18n")]
            None,
            &mut entries,
            &mut used,
        )
        .unwrap_or_else(Node::spacer);
        // Transient banners stay above the page and below modal, popup and tooltip layers.
        entries.sort_by_key(|entry| entry.layer.kind != LayerKind::Toast);
        Self { body, entries }
    }
}

fn extract(
    mut node: Node,
    inherited: Theme,
    inherited_scope: LayerScope,
    #[cfg(feature = "i18n")] inherited_direction: Option<crate::i18n::TextDirection>,
    entries: &mut Vec<Entry>,
    used: &mut BTreeSet<GlobalId>,
) -> Option<Node> {
    if let Some(id) = node.global {
        assert!(used.insert(id), "GlobalId {} is mounted twice", id.key());
    }
    let level = entries.len();
    let theme = node.style.theme.unwrap_or(inherited);
    #[cfg(feature = "i18n")]
    let direction = node.reading_direction.or(inherited_direction);
    let layer = node.layer.take();
    let scope = layer.map_or(inherited_scope, |layer| {
        inherited_scope.enter(layer, node.key)
    });
    let children = core::mem::take(&mut node.children);
    node.children = children
        .into_iter()
        .filter_map(|child| {
            extract(
                child,
                theme,
                scope,
                #[cfg(feature = "i18n")]
                direction,
                entries,
                used,
            )
        })
        .collect();
    if let Some(layer) = layer {
        node.style.theme = Some(theme);
        #[cfg(feature = "i18n")]
        {
            node.reading_direction = direction;
        }
        entries.insert(level, Entry { layer, node, scope });
        None
    } else {
        Some(node)
    }
}
