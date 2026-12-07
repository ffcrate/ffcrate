use alloc::{collections::BTreeMap, vec::Vec};

use crate::{
    Action, ActionKind, Canvas, ColorRole, Cursor, Event, Key, Layer, NodeKind, Placement, Point,
    PointerPhase, Rect, Size, layout,
    widgets::layers::{Entry, LayerKind, LayerScope},
};

use super::{Ui, UiResponse};

#[derive(Default)]
pub(super) struct State {
    anchors: BTreeMap<u64, Option<Anchor>>,
    panels: Vec<Panel>,
    modal_focus: Vec<(u64, Option<u64>)>,
    tooltips: BTreeMap<u64, u64>,
    hover_tooltips: Vec<(u64, u64)>,
    previous_hover_cards: Vec<(u64, Rect, Rect)>,
    waiting: Option<u64>,
    redraw_focus: bool,
    paint_scope: LayerScope,
    hover_scope: Option<u64>,
    modal_scope: Option<u64>,
}

#[derive(Clone, Copy)]
struct Anchor {
    bounds: Rect,
    scope: LayerScope,
    order: usize,
    hoverable: bool,
}

struct Panel {
    key: u64,
    layer: Layer,
    area: Rect,
    anchor: Rect,
    start: usize,
}

fn over_hover_card(anchor: Rect, panel: Rect, point: Point) -> bool {
    let right = anchor.x + anchor.width;
    let bottom = anchor.y + anchor.height;
    let panel_right = panel.x + panel.width;
    let panel_bottom = panel.y + panel.height;
    let bridge = if panel.x >= right {
        Rect::new(right, anchor.y, panel.x - right, anchor.height)
    } else if panel_right <= anchor.x {
        Rect::new(panel_right, anchor.y, anchor.x - panel_right, anchor.height)
    } else if panel.y >= bottom {
        Rect::new(anchor.x, bottom, anchor.width, panel.y - bottom)
    } else {
        Rect::new(
            anchor.x,
            panel_bottom,
            anchor.width,
            (anchor.y - panel_bottom).max(0.0),
        )
    };
    panel.contains(point) || bridge.contains(point)
}

impl State {
    pub(super) fn begin(
        &mut self,
        entries: &[Entry],
        hover_scope: Option<u64>,
        modal_scope: Option<u64>,
    ) {
        self.paint_scope = LayerScope::default();
        self.hover_scope = hover_scope;
        self.modal_scope = modal_scope;
        self.anchors.clear();
        self.anchors.extend(
            entries
                .iter()
                .flat_map(|entry| [entry.layer.anchor, entry.node.key])
                .filter(|key| *key != 0)
                .map(|key| (key, None)),
        );
        self.previous_hover_cards.clear();
        self.previous_hover_cards.extend(
            self.panels
                .iter()
                .filter(|panel| panel.layer.tooltip_interactive)
                .map(|panel| (panel.key, panel.anchor, panel.area)),
        );
        self.panels.clear();
        self.waiting = None;
        self.tooltips
            .retain(|id, _| entries.iter().any(|entry| entry.node.key == *id));
        self.hover_tooltips.clear();
        self.hover_tooltips.extend(
            entries
                .iter()
                .filter(|entry| {
                    entry.layer.kind == LayerKind::Tooltip && entry.layer.tooltip_hover_only
                })
                .map(|entry| (entry.layer.anchor, entry.node.key)),
        );
    }

    pub(super) fn anchor(&mut self, key: u64, bounds: Rect, order: usize, hoverable: bool) {
        if let Some(slot) = self.anchors.get_mut(&key) {
            *slot = Some(Anchor {
                bounds,
                scope: self.paint_scope,
                order,
                hoverable,
            });
        }
    }

    pub(super) fn allows_hover(&self) -> bool {
        self.hover_scope == Some(self.paint_scope.hover)
    }

    pub(super) fn allows_accessibility(&self) -> bool {
        self.modal_scope
            .is_none_or(|modal| self.paint_scope.modal == Some(modal))
    }

    pub(super) fn hover_floor(&self) -> Option<usize> {
        match self.hover_scope? {
            0 => Some(0),
            key => self
                .panels
                .iter()
                .find(|panel| panel.key == key)
                .map(|panel| panel.start),
        }
    }

    pub(super) fn focus_floor(&self) -> usize {
        self.panels
            .iter()
            .rev()
            .find(|panel| panel.layer.kind == LayerKind::Dialog)
            .map_or(0, |panel| panel.start)
    }

    pub(super) fn hit_floor(&self, point: Point) -> usize {
        self.panels
            .iter()
            .rev()
            .find(|panel| {
                panel.layer.kind == LayerKind::Dialog
                    || ((panel.layer.kind.dismiss_surface() || panel.layer.tooltip_interactive)
                        && panel.area.contains(point))
            })
            .map_or(0, |panel| panel.start)
    }

    pub(super) fn tick(&mut self, now: u64) -> bool {
        core::mem::take(&mut self.redraw_focus) || self.waiting.is_some_and(|due| now >= due)
    }

    pub(super) fn anchor_hover_changed(&self, previous: Option<Point>, current: Point) -> bool {
        self.anchors.values().flatten().any(|anchor| {
            self.hover_scope == Some(anchor.scope.hover)
                && previous.is_some_and(|point| anchor.bounds.contains(point))
                    != anchor.bounds.contains(current)
        }) || self.panels.iter().any(|panel| {
            panel.layer.tooltip_interactive
                && previous.is_some_and(|point| over_hover_card(panel.anchor, panel.area, point))
                    != over_hover_card(panel.anchor, panel.area, current)
        })
    }

    fn show_tooltip(&mut self, key: u64, active: bool, now: u64, delay_ms: u32) -> bool {
        if !active {
            self.tooltips.remove(&key);
            return false;
        }
        let start = *self.tooltips.entry(key).or_insert(now);
        if start == u64::MAX {
            return false;
        }
        let due = start.saturating_add(u64::from(delay_ms));
        if due > now {
            self.waiting = Some(self.waiting.map_or(due, |next| next.min(due)));
            return false;
        }
        true
    }
}

impl Ui {
    pub(super) fn paint_layers(&mut self, entries: &[Entry], area: Rect, canvas: &mut dyn Canvas) {
        let mut modals = Vec::new();
        let cached_layout = self.layout_cache.enabled;
        // Tooltips need the final geometry of every interactive layer.
        let is_tooltip = |entry: &&Entry| entry.layer.kind == LayerKind::Tooltip;
        for entry in entries
            .iter()
            .filter(|entry| !is_tooltip(entry))
            .chain(entries.iter().filter(is_tooltip))
        {
            if entry.covered_by_modal(self.layers.modal_scope) {
                continue;
            }
            let Entry { layer, node, scope } = entry;
            self.layers.paint_scope = *scope;
            let viewport_area = if layer.kind == LayerKind::Toast {
                self.toast_timers.park(&node.toast_waiting);
                area.inset(self.toast_insets)
            } else {
                area
            };
            let viewport = Size::new(viewport_area.width, viewport_area.height);
            let fills_window = layer.placement == Placement::Fill;
            let available = if fills_window || layer.placement == Placement::BottomDock {
                viewport
            } else {
                Size::new(
                    (viewport.width - 16.0).max(0.0),
                    (viewport.height - 16.0).max(0.0),
                )
            };
            let anchor = if layer.anchor == 0 {
                Anchor {
                    bounds: Rect::default(),
                    scope: *scope,
                    order: 0,
                    hoverable: false,
                }
            } else if let Some(anchor) = self.layers.anchors.get(&layer.anchor).copied().flatten() {
                anchor
            } else {
                self.layers.tooltips.remove(&node.key);
                continue;
            };
            if layer.kind == LayerKind::Tooltip {
                let hovered = self.pointer.is_some_and(|point| {
                    anchor.bounds.contains(point) && anchor.order >= self.hover_order_at(point)
                });
                let over_card = layer.tooltip_interactive
                    && self.pointer.is_some_and(|point| {
                        self.layers
                            .previous_hover_cards
                            .iter()
                            .any(|&(key, old_anchor, panel)| {
                                key == node.key
                                    && old_anchor == anchor.bounds
                                    && over_hover_card(anchor.bounds, panel, point)
                            })
                    });
                let focused = !layer.tooltip_hover_only
                    && self.focus == Some(layer.anchor)
                    && anchor.order
                        >= self.hover_order_at(Point::new(
                            anchor.bounds.x + anchor.bounds.width * 0.5,
                            anchor.bounds.y + anchor.bounds.height * 0.5,
                        ));
                if !self.layers.show_tooltip(
                    node.key,
                    anchor.hoverable
                        && self.layers.hover_scope == Some(anchor.scope.hover)
                        && (hovered || focused || over_card),
                    self.now,
                    layer.tooltip_delay_ms,
                ) {
                    continue;
                }
            }
            // Keep geometry separate while retaining the window's interaction keys.
            self.layout_cache.layer = node.global;
            self.layout_cache.enabled = cached_layout && node.global.is_some();
            let size = if fills_window {
                viewport
            } else if layer.kind == LayerKind::Dialog && node.kind == NodeKind::ScrollView {
                let width = node
                    .style
                    .width
                    .unwrap_or(available.width)
                    .min(available.width);
                let padding = node.style.padding;
                let content_padding = node.content_padding;
                let content = node.scrollbar.content_bounds(
                    Rect::new(
                        0.0,
                        0.0,
                        (width - padding.x() - content_padding.x()).max(0.0),
                        layout::UNBOUNDED,
                    ),
                    node.style.direction.axis(),
                    false,
                );
                Size::new(
                    width,
                    self.layout_cache
                        .content_size(
                            node.key,
                            node,
                            Size::new(content.width, content.height),
                            canvas,
                            |measure, size| measure.content_size(node, size),
                        )
                        .height
                        + padding.y()
                        + content_padding.y(),
                )
            } else {
                self.layout_cache.layer_size(node, available, canvas)
            };
            let size = Size::new(
                size.width.min(available.width),
                size.height.min(available.height),
            );
            let point = layer.placement.position(viewport, anchor.bounds, size);
            let bounds = Rect::new(
                viewport_area.x + point.x,
                viewport_area.y + point.y,
                size.width,
                size.height,
            );
            let start = self.hits.len();
            let input_regions_start = self.input_regions.len();
            let cursor_start = self.cursor_regions.len();
            let interactive = layer.kind.dismiss_surface() || layer.tooltip_interactive;
            if interactive {
                let cursor_area = if layer.kind == LayerKind::Dialog {
                    area
                } else {
                    bounds
                };
                self.cursor_regions.push((cursor_area, Cursor::Default));
            }
            if layer.kind == LayerKind::Dialog {
                #[cfg(all(debug_assertions, feature = "desktop"))]
                self.inspection_regions.record(None, area, area);
                modals.push(node.key);
                canvas.fill(
                    area,
                    ColorRole::Shadow
                        .resolve(node.style.theme.unwrap_or_default())
                        .with_alpha(135),
                    0.0,
                );
            }
            let previous_inert = self.painting_inert;
            let read_only = layer.kind == LayerKind::Tooltip && !layer.tooltip_interactive;
            self.painting_inert |= read_only;
            self.paint_node(node, bounds, area, 1, None, canvas);
            self.painting_inert = previous_inert;
            if read_only {
                self.hits.truncate(start);
                self.input_regions.truncate(input_regions_start);
                self.cursor_regions.truncate(cursor_start);
            }
            let presented = self
                .layers
                .anchors
                .get(&node.key)
                .and_then(|anchor| anchor.as_ref())
                .map_or(Rect::default(), |anchor| anchor.bounds);
            if interactive && layer.kind != LayerKind::Dialog {
                self.cursor_regions[cursor_start].0 = presented;
            }
            self.layers.panels.push(Panel {
                key: node.key,
                layer: *layer,
                area: presented,
                anchor: anchor.bounds,
                start,
            });
        }
        self.layout_cache.layer = None;
        self.layout_cache.enabled = cached_layout;
        self.layers.paint_scope = LayerScope::default();
        self.reconcile_modal_focus(&modals);
    }

    fn reconcile_modal_focus(&mut self, modals: &[u64]) {
        let common = modals
            .iter()
            .zip(&self.layers.modal_focus)
            .take_while(|(key, (previous, _))| *key == previous)
            .count();
        if common == modals.len() && common == self.layers.modal_focus.len() {
            return;
        }
        let before = self.focus;
        let restored = self
            .layers
            .modal_focus
            .get(common)
            .and_then(|(_, saved)| *saved);
        self.layers.modal_focus.truncate(common);
        self.layers
            .modal_focus
            .extend(modals[common..].iter().map(|key| (*key, before)));
        let active = &self.hits[self.layers.focus_floor()..];
        let is_focusable = |key| active.iter().any(|hit| hit.key == key && hit.focusable);
        self.focus = if common < modals.len() {
            self.menu = None;
            before
                .filter(|key| is_focusable(*key))
                .or_else(|| active.iter().find(|hit| hit.tabbable()).map(|hit| hit.key))
        } else {
            restored
                .filter(|key| is_focusable(*key))
                .or(before.filter(|key| is_focusable(*key)))
        };
        if before != self.focus {
            self.layers.redraw_focus = true;
        }
    }

    pub(super) fn handle_layer_event(&mut self, event: &Event, response: &mut UiResponse) -> bool {
        if let Event::Pointer(pointer) = event
            && pointer.phase == PointerPhase::Down
        {
            for &(anchor, key) in &self.layers.hover_tooltips {
                if self
                    .layers
                    .anchors
                    .get(&anchor)
                    .and_then(|bounds| *bounds)
                    .is_some_and(|anchor| {
                        anchor.bounds.contains(pointer.position)
                            && self.layers.hover_scope == Some(anchor.scope.hover)
                    })
                {
                    self.layers.tooltips.insert(key, u64::MAX);
                    response.redraw = true;
                }
            }
        }
        if matches!(
            event,
            Event::Key {
                key: Key::Escape,
                ..
            }
        ) && let Some(tooltip) = self
            .layers
            .panels
            .iter()
            .rev()
            .find(|panel| panel.layer.kind == LayerKind::Tooltip)
        {
            self.layers.tooltips.insert(tooltip.key, u64::MAX);
            response.redraw = true;
            return true;
        }
        let Some(panel) = self
            .layers
            .panels
            .iter()
            .rev()
            .find(|panel| panel.layer.kind.dismiss_surface())
        else {
            return false;
        };
        let dismiss = match event {
            Event::Key {
                key: Key::Escape, ..
            } => panel.layer.dismiss != 0,
            Event::Pointer(pointer) if pointer.phase == PointerPhase::Down => {
                let outside = !panel.area.contains(pointer.position);
                if outside && panel.layer.kind == LayerKind::Dialog && !panel.layer.outside {
                    return true;
                }
                outside
                    && !panel.anchor.contains(pointer.position)
                    && panel.layer.outside
                    && panel.layer.dismiss != 0
            }
            _ => false,
        };
        if !dismiss {
            return false;
        }
        let continues = panel.layer.outside_passthrough && matches!(event, Event::Pointer(_));
        let mut action = Action::new(panel.key, panel.layer.dismiss, ActionKind::Press);
        if continues
            || (panel.layer.placement == Placement::BottomDock
                && matches!(event, Event::Pointer(_)))
        {
            action.value = "outside".into();
        }
        response.actions.push(action);
        response.redraw = true;
        !continues
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Color, ColorToken, Dialog, Gesture, GesturePhase, GlobalId, ImageFit, Modifiers, Node,
        PointerEvent, Popover, Property, StyleRule, Tooltip, When,
    };
    use alloc::string::String;

    #[derive(Default)]
    struct Probe {
        text: Vec<String>,
        colors: Vec<Color>,
    }

    impl Canvas for Probe {
        fn fill(&mut self, _: Rect, color: Color, _: f32) {
            self.colors.push(color);
        }
        fn text(&mut self, _: Point, text: &str, _: &str, _: f32, _: bool, _: Color) {
            self.text.push(text.into());
        }
        fn measure_text(&mut self, value: &str, _: &str, _: f32, _: bool) -> f32 {
            value.len() as f32 * 8.0
        }
        fn image(&mut self, _: Rect, _: &str, _: ImageFit) {}
        fn push_clip(&mut self, _: Rect) {}
        fn pop_clip(&mut self) {}
    }

    #[test]
    fn outside_dismissal_uses_the_moved_panel_instead_of_its_layout_slot() {
        let panel_id = GlobalId::new(70);
        let root = crate::view! {
            <Stack>
                <Pressable key={1} action={2} width={340.0} height={210.0} />
                <Popup id={panel_id} anchor={0} placement={Placement::TopStart} on_dismiss={4}>
                    <View width={124.0} height={90.0} translate={(156.0, 24.0)}>
                        <Pressable key={10} action={11} height={28.0} />
                    </View>
                </Popup>
            </Stack>
        };
        let mut ui = Ui::new();
        ui.paint(&root, Size::new(340.0, 210.0), &mut Probe::default());
        let pointer =
            |phase, x, y, now| Event::Pointer(PointerEvent::new(1, phase, Point::new(x, y), now));
        assert!(
            ui.event(pointer(PointerPhase::Down, 203.0, 100.0, 10))
                .actions
                .is_empty()
        );
        assert!(
            ui.event(pointer(PointerPhase::Up, 203.0, 100.0, 20))
                .actions
                .is_empty()
        );
        assert!(
            ui.event(pointer(PointerPhase::Down, 203.0, 43.0, 30))
                .actions
                .is_empty()
        );
        let press = ui.event(pointer(PointerPhase::Up, 203.0, 43.0, 40));
        assert_eq!(press.actions[0].id, 11);
        let outside = ui.event(pointer(PointerPhase::Down, 33.0, 60.0, 50));
        assert_eq!(outside.actions[0].id, 4);
    }

    #[test]
    fn hover_card_keeps_its_button_reachable_across_the_gap() {
        let content = crate::view! {
            <View width={120.0} height={40.0}>
                <Pressable key={3} action={4} width={110.0} height={28.0}>
                    <Text text="Apply" />
                </Pressable>
            </View>
        };
        let tip = Tooltip::with_content(GlobalId::new(72), 1, content)
            .placement(Placement::Right)
            .delay_ms(0)
            .interactive_on_hover();
        let root = crate::view! {
            <Stack>
                <Pressable key={1} action={2} width={40.0} height={24.0} />
                {Node::from(tip)}
            </Stack>
        };
        let pointer =
            |phase, x, y, now| Event::Pointer(PointerEvent::new(1, phase, Point::new(x, y), now));
        let mut ui = Ui::new();
        let shown = |ui: &mut Ui| {
            let mut probe = Probe::default();
            ui.paint(&root, Size::new(300.0, 130.0), &mut probe);
            probe.text.iter().any(|text| text == "Apply")
        };
        assert!(!shown(&mut ui));
        ui.event(pointer(PointerPhase::Move, 25.0, 18.0, 10));
        assert!(shown(&mut ui));
        ui.event(pointer(PointerPhase::Move, 44.0, 18.0, 20));
        assert!(shown(&mut ui));
        ui.event(pointer(PointerPhase::Move, 64.0, 18.0, 30));
        assert!(shown(&mut ui));
        ui.event(pointer(PointerPhase::Down, 64.0, 18.0, 40));
        let press = ui.event(pointer(PointerPhase::Up, 64.0, 18.0, 50));
        assert!(press.actions.iter().any(|action| action.id == 4));
        ui.event(pointer(PointerPhase::Move, 70.0, 81.0, 60));
        assert!(!shown(&mut ui));
    }

    #[test]
    fn hover_only_tooltip_stops_on_press_and_ignores_retained_focus() {
        let root = Node::column()
            .child(Node::pressable().key(1).action(2).width(100.0).height(30.0))
            .child(
                Tooltip::new(GlobalId::new(10), 1, "Staff details")
                    .delay_ms(0)
                    .hover_only(),
            );
        let mut ui = Ui::new();
        let shows_tip = |ui: &mut Ui| {
            let mut probe = Probe::default();
            ui.paint(&root, Size::new(360.0, 200.0), &mut probe);
            probe.text.iter().any(|text| text == "Staff details")
        };
        assert!(!shows_tip(&mut ui));
        assert!(ui.focus_widget(1, false));
        assert!(!shows_tip(&mut ui));
        let pointer =
            |phase, x, at| Event::Pointer(PointerEvent::new(1, phase, Point::new(x, 15.0), at));
        ui.event(pointer(PointerPhase::Move, 20.0, 10));
        assert!(shows_tip(&mut ui));
        ui.event(pointer(PointerPhase::Down, 20.0, 20));
        assert!(!shows_tip(&mut ui));
        let press = ui.event(pointer(PointerPhase::Up, 20.0, 30));
        assert!(press.actions.iter().any(|action| action.id == 2));
        assert!(!shows_tip(&mut ui));
        ui.event(pointer(PointerPhase::Move, 320.0, 40));
        assert!(!shows_tip(&mut ui));
        ui.event(pointer(PointerPhase::Move, 20.0, 50));
        assert!(shows_tip(&mut ui));
    }

    #[test]
    fn an_overlay_blocks_backdrop_hover_styles_gestures_and_tooltips() {
        let hover_color = Color::rgb(31, 107, 233);
        let root = |overlay: Option<Node>| {
            Node::column()
                .child(
                    Node::pressable()
                        .key(1)
                        .action(1)
                        .width(112.0)
                        .height(32.0)
                        .classes([StyleRule::paint(
                            When::HOVER,
                            Property::Background,
                            ColorToken::Solid(hover_color),
                        )])
                        .on_gesture(Gesture::HOVER, GesturePhase::Began, 2)
                        .on_gesture(Gesture::HOVER, GesturePhase::Changed, 2),
                )
                .children(overlay)
                .child(Tooltip::new(GlobalId::new(10), 1, "Background tip").delay_ms(0))
        };
        let dialog = Node::from(
            Dialog::new(
                GlobalId::new(20),
                "Calendar",
                Node::column()
                    .width(176.0)
                    .child(Node::pressable().key(3).action(3).height(32.0))
                    .child(Tooltip::new(GlobalId::new(30), 3, "Dialog tip").delay_ms(0)),
            )
            .on_dismiss(4),
        );
        let popup = Node::from(Popover::new(
            GlobalId::new(40),
            1,
            "Details",
            Node::label().text("Panel"),
        ));
        let moving =
            |point, time| Event::Pointer(PointerEvent::new(0, PointerPhase::Move, point, time));
        let paint = |ui: &mut Ui, root: &Node| {
            let mut probe = Probe::default();
            ui.paint(root, Size::new(400.0, 340.0), &mut probe);
            probe
        };
        for overlay in [popup, dialog] {
            let mut ui = Ui::new();
            let base = root(None);
            paint(&mut ui, &base);
            assert!(
                ui.event(moving(Point::new(12.0, 12.0), 10))
                    .actions
                    .iter()
                    .any(|action| action.id == 2)
            );
            let probe = paint(&mut ui, &base);
            assert!(probe.text.iter().any(|text| text == "Background tip"));
            assert!(probe.colors.contains(&hover_color));

            let covered = root(Some(overlay));
            let probe = paint(&mut ui, &covered);
            assert!(probe.text.iter().all(|text| text != "Background tip"));
            assert!(!probe.colors.contains(&hover_color));
            assert!(
                ui.event(moving(Point::new(14.0, 12.0), 20))
                    .actions
                    .iter()
                    .all(|action| action.id != 2)
            );
            if let Some(button) = ui.hits.iter().find(|hit| hit.key == 3) {
                let inside = Point::new(button.area.x + 10.0, button.area.y + 10.0);
                ui.event(moving(inside, 30));
                assert!(
                    paint(&mut ui, &covered)
                        .text
                        .iter()
                        .any(|text| text == "Dialog tip")
                );
                ui.event(moving(Point::new(14.0, 12.0), 40));
                paint(&mut ui, &covered);
                let escape = Event::Key {
                    key: Key::Escape,
                    modifiers: Modifiers::default(),
                };
                assert!(ui.event(escape.clone()).actions.is_empty());
                assert!(
                    paint(&mut ui, &covered)
                        .text
                        .iter()
                        .all(|text| text != "Dialog tip")
                );
                assert!(ui.event(escape).actions.iter().any(|action| action.id == 4));
            }
        }
    }

    #[test]
    fn a_moving_pointer_surface_reconciles_styles_gestures_and_tooltips_at_rest() {
        use crate::{ContextMenu, Cursor, MenuItem};

        let hover_color = Color::rgb(31, 107, 233);
        let root = |pane_x: Option<f32>| {
            Node::stack()
                .child(
                    Node::pressable()
                        .key(1)
                        .action(10)
                        .width(120.0)
                        .height(55.0)
                        .cursor(Cursor::Pointer)
                        .classes([StyleRule::paint(
                            When::HOVER,
                            Property::Background,
                            ColorToken::Solid(hover_color),
                        )])
                        .on_hover(11, 12)
                        .context_menu(ContextMenu::new([MenuItem::action("Open", 13)])),
                )
                .child(Tooltip::new(GlobalId::new(20), 1, "Desktop tip").delay_ms(0))
                .children(pane_x.map(|x| {
                    Node::view()
                        .key(30)
                        .width(144.0)
                        .height(90.0)
                        .translate(x, 0.0)
                        .pointer_surface(0)
                }))
        };
        let mut ui = Ui::new();
        let point = Point::new(25.0, 20.0);
        let pointer = |phase, time| Event::Pointer(PointerEvent::new(1, phase, point, time));
        let paint = |ui: &mut Ui, scene: &Node| {
            let mut probe = Probe::default();
            ui.paint_frame(
                scene,
                Size::new(360.0, 200.0),
                crate::Edges::default(),
                &mut probe,
                true,
            );
            probe
        };
        let hover_tip = |probe: &Probe| probe.text.iter().any(|value| value == "Desktop tip");
        let bare = root(None);
        paint(&mut ui, &bare);
        assert_eq!(ui.event(pointer(PointerPhase::Move, 10)).actions[0].id, 11);
        let exposed = paint(&mut ui, &bare);
        assert!(hover_tip(&exposed));
        assert!(exposed.colors.contains(&hover_color));

        ui.event(pointer(PointerPhase::Down, 20));
        ui.invalidate_layout();
        let covered = root(Some(0.0));
        assert!(!hover_tip(&paint(&mut ui, &covered)));
        assert_eq!(ui.cursor_at(point), Cursor::Default);
        let refreshed = ui.event(Event::Tick(22));
        assert!(refreshed.redraw);
        assert_eq!(refreshed.actions[0].id, 12);
        assert!(!paint(&mut ui, &covered).colors.contains(&hover_color));
        assert!(ui.event(pointer(PointerPhase::Up, 23)).actions.is_empty());
        ui.event(Event::ContextMenu(point));
        assert!(ui.menu.is_none());

        ui.invalidate_layout();
        let moved = root(Some(165.0));
        assert!(hover_tip(&paint(&mut ui, &moved)));
        assert_eq!(ui.cursor_at(point), Cursor::Pointer);
        let refreshed = ui.event(Event::Tick(48));
        assert!(refreshed.redraw);
        assert_eq!(refreshed.actions[0].id, 11);
        assert!(paint(&mut ui, &moved).colors.contains(&hover_color));
    }

    #[test]
    fn a_stationary_file_drag_is_reconciled_when_a_blank_surface_covers_it() {
        use crate::FileDropZone;

        let scene = |covered: bool| {
            Node::stack()
                .child(FileDropZone::new(1, 2, "Pictures").extensions(&["png"]))
                .children(
                    covered.then(|| Node::view().width(160.0).height(110.0).pointer_surface(0)),
                )
        };
        let mut ui = Ui::new();
        let paint = |ui: &mut Ui, covered| {
            ui.paint(
                &scene(covered),
                Size::new(300.0, 180.0),
                &mut Probe::default(),
            );
        };
        let point = Point::new(20.0, 20.0);
        paint(&mut ui, false);
        assert_eq!(ui.track_file_drag(Some(point)), (true, true));
        paint(&mut ui, true);
        assert_eq!(ui.file_hover, None);
        assert!(ui.event(Event::Tick(10)).redraw);
        paint(&mut ui, false);
        assert_eq!(ui.file_hover, Some(1));
        paint(&mut ui, true);
        let response = ui.event(Event::FilesDropped {
            position: point,
            files: alloc::vec!["/tmp/picture.png".into()],
        });
        assert!(response.actions.is_empty());
    }
}
