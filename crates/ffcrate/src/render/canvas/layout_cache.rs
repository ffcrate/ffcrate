use alloc::{collections::BTreeMap, rc::Rc};

use crate::{Canvas, GlobalId, Node, Rect, Size, animation::Disclosures, layout};

#[derive(Default)]
pub(super) struct LayoutCache {
    pub(super) enabled: bool,
    pub(super) layout_transition: bool,
    sort: Option<crate::dnd::Projection>,
    pub(super) disclosures: Disclosures,
    pub(super) layer: Option<GlobalId>,
    body: Entries,
    layers: BTreeMap<GlobalId, Entries>,
}

#[derive(Default)]
struct Entries {
    intrinsic: Option<(Size, Size)>,
    content: BTreeMap<u64, (Size, Size)>,
    flows: BTreeMap<u64, (Size, Rc<[Rect]>)>,
    lines: layout::Paragraphs,
    measurements: layout::Measurements,
}

impl LayoutCache {
    pub(super) fn set_sort_order(&mut self, sort: Option<crate::dnd::Projection>) {
        if self.sort != sort {
            self.sort = sort;
            self.clear();
        }
    }

    pub(super) fn clear(&mut self) {
        self.enabled = false;
        self.layer = None;
        self.body = Entries::default();
        self.layers.clear();
    }

    pub(super) fn take_layer(&mut self, id: GlobalId) -> Option<Self> {
        let body = self.layers.remove(&id)?;
        Some(Self {
            body,
            ..Self::default()
        })
    }

    pub(super) fn has_layers(&self) -> bool {
        !self.layers.is_empty()
    }

    fn entries(&mut self) -> &mut Entries {
        match self.layer {
            Some(layer) => self.layers.entry(layer).or_default(),
            None => &mut self.body,
        }
    }

    fn cacheable(&self, node: &Node) -> bool {
        self.enabled && (!self.has_layout_motion() || node.measure_key != 0)
    }

    fn has_layout_motion(&self) -> bool {
        self.layout_transition || self.disclosures.active
    }

    fn engine<'a>(&'a mut self, canvas: &'a mut dyn Canvas) -> layout::Measure<'a> {
        let memoize = self.enabled && (self.layer.is_some() || self.has_layout_motion());
        let (memo, paragraphs) = if memoize {
            let entries = match self.layer {
                Some(layer) => self.layers.entry(layer).or_default(),
                None => &mut self.body,
            };
            (Some(&mut entries.measurements), Some(&mut entries.lines))
        } else {
            (None, None)
        };
        layout::Measure {
            canvas,
            disclosures: Some(&self.disclosures),
            memo,
            paragraphs,
            sort: self.sort,
        }
    }

    pub(super) fn measure(
        &mut self,
        node: &Node,
        available: Size,
        canvas: &mut dyn Canvas,
    ) -> Size {
        self.engine(canvas).measure(node, available)
    }

    pub(super) fn layer_size(
        &mut self,
        node: &Node,
        available: Size,
        canvas: &mut dyn Canvas,
    ) -> Size {
        if !self.cacheable(node) {
            return self.measure(node, available, canvas);
        }
        if let Some((_, size)) = self
            .entries()
            .intrinsic
            .filter(|(limits, _)| *limits == available)
        {
            return size;
        }
        let size = self.measure(node, available, canvas);
        self.entries().intrinsic = Some((available, size));
        size
    }

    pub(super) fn content_size(
        &mut self,
        key: u64,
        node: &Node,
        available: Size,
        canvas: &mut dyn Canvas,
        measure: impl FnOnce(&mut layout::Measure<'_>, Size) -> Size,
    ) -> Size {
        if self.cacheable(node) {
            if let Some((_, size)) = self
                .entries()
                .content
                .get(&key)
                .filter(|(size, _)| *size == available)
            {
                return *size;
            }
            let size = measure(&mut self.engine(canvas), available);
            self.entries().content.insert(key, (available, size));
            size
        } else {
            measure(&mut self.engine(canvas), available)
        }
    }

    pub(super) fn flow(
        &mut self,
        key: u64,
        node: &Node,
        bounds: Rect,
        canvas: &mut dyn Canvas,
    ) -> Rc<[Rect]> {
        let size = Size::new(bounds.width, bounds.height);
        let cacheable = self.cacheable(node);
        if cacheable
            && let Some((_, flow)) = self
                .entries()
                .flows
                .get(&key)
                .filter(|(cached, _)| *cached == size)
        {
            return flow.clone();
        }
        let local = Rect::new(0.0, 0.0, bounds.width, bounds.height);
        let flow: Rc<[Rect]> = self.engine(canvas).flow(node, local).into();
        if cacheable {
            self.entries().flows.insert(key, (size, flow.clone()));
        }
        flow
    }

    pub(super) fn lines(
        &mut self,
        key: u64,
        node: &Node,
        width: f32,
        canvas: &mut dyn Canvas,
    ) -> Rc<[layout::Line]> {
        if self.enabled {
            self.entries().lines.lines(key, node, width, canvas)
        } else {
            layout::lines(&node.text, width, node, canvas).into()
        }
    }
}

pub(super) fn placed(mut child: Rect, bounds: Rect, rtl: bool) -> Rect {
    if rtl {
        child.x = bounds.width - child.x - child.width;
    }
    child.x += bounds.x;
    child.y += bounds.y;
    child
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Edges, Event, ImageFit, Point, Ui};

    #[derive(Default)]
    struct Measurements(usize, usize);

    impl Canvas for Measurements {
        fn fill(&mut self, _: Rect, _: Color, _: f32) {}
        fn text(&mut self, _: Point, _: &str, _: &str, _: f32, _: bool, _: Color) {}
        fn measure_text(&mut self, value: &str, _: &str, _: f32, bold: bool) -> f32 {
            self.0 += 1;
            self.1 += usize::from(!bold);
            value.len() as f32 * 7.0
        }
        fn image(&mut self, _: Rect, _: &str, _: ImageFit) {}
        fn push_clip(&mut self, _: Rect) {}
        fn pop_clip(&mut self) {}
    }

    #[test]
    fn a_retained_local_text_area_grows_and_scrolls_at_its_limit() {
        use crate::{Key, Modifiers, TextAreaGrowth};

        let mut ui = Ui::new();
        let root = Node::column().child(
            Node::text_area()
                .key(7)
                .auto_grow(TextAreaGrowth::new(1, 3).max_height(70.0))
                .padding_edges(Edges {
                    top: 5.0,
                    right: 3.0,
                    bottom: 7.0,
                    left: 11.0,
                }),
        );
        let mut canvas = Measurements::default();
        let paint = |ui: &mut Ui, canvas: &mut Measurements| {
            ui.paint_frame(
                &root,
                Size::new(230.0, 170.0),
                Edges::default(),
                canvas,
                true,
            );
            ui.focused_edit_hit().unwrap_or(&ui.hits[0]).area.height
        };
        assert_eq!(paint(&mut ui, &mut canvas), 32.0);
        assert!(ui.focus_widget(7, false));
        ui.event(Event::Text("One\nTwo".into()));
        assert_eq!(paint(&mut ui, &mut canvas), 52.0);
        ui.event(Event::Text("\nThree\nFour\nFive".into()));
        assert_eq!(paint(&mut ui, &mut canvas), 70.0);
        assert!(ui.edits[&7].y_offset > 0.0);
        assert!(
            ui.event(Event::Wheel {
                position: Point::new(28.0, 26.0),
                dx: 0.0,
                dy: -80.0
            })
            .redraw
        );
        assert_eq!(paint(&mut ui, &mut canvas), 70.0);
        assert_eq!(ui.edits[&7].y_offset, 0.0);
        ui.set_scroll_physics(crate::ScrollPhysics::Ios);
        for (phase, y, at) in [
            (crate::PointerPhase::Down, 52.0, 100),
            (crate::PointerPhase::Move, 30.0, 120),
            (crate::PointerPhase::Up, 30.0, 250),
        ] {
            ui.event(Event::Pointer(crate::PointerEvent::new(
                1,
                phase,
                Point::new(24.0, y),
                at,
            )));
        }
        paint(&mut ui, &mut canvas);
        assert!(ui.edits[&7].y_offset > 0.0);
        ui.event(Event::Key {
            key: Key::A,
            modifiers: Modifiers {
                shortcut: true,
                shift: false,
            },
        });
        ui.event(Event::Text("Short again".into()));
        assert_eq!(paint(&mut ui, &mut canvas), 32.0);
        assert_eq!(ui.edits[&7].scroll_limit.y, 0.0);
    }

    #[test]
    fn a_growing_text_area_measures_wrapped_lines_at_the_available_width() {
        let editor = Node::text_area()
            .auto_grow(crate::TextAreaGrowth::new(1, 3))
            .padding(4.0)
            .text("One two three four five six");
        let mut canvas = Measurements::default();
        assert_eq!(
            layout::measure(&editor, Size::new(260.0, 180.0), &mut canvas).height,
            28.0
        );
        assert_eq!(
            layout::measure(&editor, Size::new(61.0, 180.0), &mut canvas).height,
            68.0
        );
    }

    #[test]
    fn a_docked_keyboard_reveals_the_focused_editor_in_its_scroll_view() {
        let root = Node::column().child(Node::spacer().height(35.0)).child(
            Node::scroll_view()
                .key(7)
                .height(225.0)
                .child(Node::spacer().height(173.0))
                .child(Node::input().key(8)),
        );
        let mut ui = Ui::new();
        let mut canvas = Measurements::default();
        let size = Size::new(260.0, 290.0);
        ui.paint_frame(&root, size, Edges::default(), &mut canvas, true);
        assert!(ui.focus_widget(8, false));
        assert!(ui.focused_edit_hit().unwrap().area.y > 160.0);
        ui.set_keyboard_viewport(Some(160.0));
        ui.paint_frame(&root, size, Edges::default(), &mut canvas, true);
        let focus = ui.focused_edit_hit().unwrap();
        assert!(focus.area.y + focus.area.height <= 152.0);
        assert!(ui.scroll[&7].offset > 0.0);
        ui.set_keyboard_viewport(None);
        ui.paint_frame(&root, size, Edges::default(), &mut canvas, true);
        assert_eq!(ui.scroll[&7].offset, 0.0);
        assert_eq!(ui.focused(), Some(8));
    }

    #[test]
    fn chat_moves_as_a_unit_and_preserves_the_scroll_anchor() {
        use crate::{
            Align, Basis, KeyboardChatScrollView, KeyboardStickyView, PointerEvent, PointerPhase,
        };

        let chat = KeyboardChatScrollView::new(
            7,
            (0..20).map(|row| {
                Node::label()
                    .text(alloc::format!("Message {row}"))
                    .height(24.0)
            }),
        )
        .with_composer(
            KeyboardStickyView::new(
                Node::row()
                    .align(Align::End)
                    .child(Node::input().key(8).flex(1.0))
                    .child(Node::pressable().key(9).action(19).width(48.0).height(38.0)),
            )
            .keyboard_gap(4.0),
        )
        .flex(1.0)
        .flex_basis(Basis::Pixels(0.0));
        let root = Node::column()
            .child(Node::spacer().height(30.0))
            .child(chat);
        let mut canvas = Measurements::default();
        let mut ui = Ui::new();
        let paint = |ui: &mut Ui, canvas: &mut Measurements| {
            ui.paint_frame(
                &root,
                Size::new(260.0, 360.0),
                Edges::default(),
                canvas,
                true,
            );
        };
        paint(&mut ui, &mut canvas);
        assert!(ui.focus_widget(8, false));
        for top in [320.0, 270.0, 212.0] {
            ui.set_keyboard_viewport(Some(top));
            paint(&mut ui, &mut canvas);
            let editor = ui.focused_edit_hit().unwrap();
            let list = ui.hits.iter().find(|hit| hit.key == 7).unwrap();
            assert_eq!(editor.area.y + editor.area.height, top - 4.0);
            assert_eq!(list.area.y + list.area.height, editor.area.y - 8.0);
            assert_eq!(ui.scroll[&7].offset, list.max_scroll);
        }

        let button = ui.hits.iter().find(|hit| hit.key == 9).unwrap();
        let point = Point::new(button.area.x + 10.0, button.area.y + 10.0);
        ui.event(Event::Pointer(PointerEvent::new(
            1,
            PointerPhase::Down,
            point,
            100,
        )));
        let release = ui.event(Event::Pointer(PointerEvent::new(
            1,
            PointerPhase::Up,
            point,
            110,
        )));
        assert!(release.actions.iter().any(|action| action.id == 19));
        assert_eq!(ui.focused(), Some(8));

        ui.scroll.get_mut(&7).unwrap().offset = 50.0;
        ui.set_keyboard_viewport(None);
        paint(&mut ui, &mut canvas);
        assert_eq!(ui.scroll[&7].offset, 50.0);
        let editor = ui.focused_edit_hit().unwrap();
        assert_eq!(editor.area.y + editor.area.height, 360.0);
    }

    #[test]
    fn sticky_keyboard_view_moves_its_editor_without_panning_the_root() {
        let root = Node::column()
            .child(Node::pressable().key(1).height(25.0))
            .child(Node::spacer().flex(1.0))
            .child(crate::KeyboardStickyView::new(Node::input().key(2)).keyboard_gap(6.0));
        let mut ui = Ui::new();
        let mut canvas = Measurements::default();
        let paint = |ui: &mut Ui, canvas: &mut Measurements| {
            ui.paint_frame(
                &root,
                Size::new(240.0, 260.0),
                Edges::default(),
                canvas,
                true,
            );
        };
        paint(&mut ui, &mut canvas);
        assert!(ui.focus_widget(2, false));
        ui.set_keyboard_viewport(Some(176.0));
        paint(&mut ui, &mut canvas);
        assert_eq!(ui.hits.iter().find(|hit| hit.key == 1).unwrap().area.y, 0.0);
        let editor = ui.focused_edit_hit().unwrap();
        assert_eq!(editor.area.y + editor.area.height, 170.0);
    }

    #[test]
    fn a_scroll_only_frame_measures_newly_visible_text_without_relaying_out_the_list() {
        let content = |count| {
            Node::scroll_view().key(7).children((0..count).map(|row| {
                Node::label()
                    .height(24.0)
                    .text(alloc::format!("Order {row}"))
            }))
        };
        let mut ui = Ui::new();
        let size = Size::new(250.0, 240.0);
        let root = content(250);
        let paint = |ui: &mut Ui, root: &Node| {
            let mut counter = Measurements::default();
            ui.paint_frame(root, size, Edges::default(), &mut counter, true);
            counter.0
        };
        assert!(paint(&mut ui, &root) >= 250);
        let wheel = |dy| Event::Wheel {
            position: Point::new(50.0, 100.0),
            dx: 0.0,
            dy,
        };
        assert!(ui.event(wheel(24.0)).redraw);
        assert!(paint(&mut ui, &root) < 5);
        assert!(ui.event(wheel(-24.0)).redraw);
        assert_eq!(paint(&mut ui, &root), 0);
        ui.invalidate_layout();
        assert!(paint(&mut ui, &content(300)) >= 300);
    }

    #[test]
    fn popup_entering_and_scrolling_reuse_wrapped_layout() {
        use crate::{Entering, Placement, Popup, Pose, PresencePreset};

        let root = |paragraphs| {
            let content = Node::scroll_view()
                .key(7)
                .children((0..paragraphs).map(|row| {
                    Node::label()
                        .wrap(true)
                        .text(alloc::format!("Section {row} describing the available options and how to use each part of the documentation."))
                }));
            Node::stack().child(
                Popup::new(
                    GlobalId::new(80),
                    0,
                    Node::column()
                        .width(280.0)
                        .height(280.0)
                        .child(content.flex(1.0))
                        .entering(
                            Entering::preset(PresencePreset::Fade(None))
                                .from(Pose::IDENTITY.translate(100.0, 0.0).opacity(0.5))
                                .duration(240),
                        ),
                )
                .placement(Placement::TopEnd),
            )
        };
        let mut ui = Ui::new();
        let mut size = Size::new(610.0, 320.0);
        let paint = |ui: &mut Ui, root: &Node, size: Size| {
            let mut canvas = Measurements::default();
            ui.paint_frame(root, size, Edges::default(), &mut canvas, true);
            canvas.0
        };
        let docs = root(48);
        let initial = paint(&mut ui, &docs, size);
        assert!(initial > 200);
        assert!(ui.event(Event::Tick(120)).redraw);
        assert_eq!(paint(&mut ui, &docs, size), 0);
        assert!(ui.event(Event::Tick(240)).redraw);
        assert_eq!(paint(&mut ui, &docs, size), 0);

        let wheel = |dy| Event::Wheel {
            position: Point::new(450.0, 120.0),
            dx: 0.0,
            dy,
        };
        assert!(ui.event(wheel(50.0)).redraw);
        assert!(paint(&mut ui, &docs, size) < initial / 8);
        assert_eq!(ui.scroll[&7].offset, 50.0);
        assert!(ui.event(wheel(-50.0)).redraw);
        assert_eq!(paint(&mut ui, &docs, size), 0);

        let extent = |ui: &Ui| ui.hits.iter().find(|hit| hit.key == 7).unwrap().max_scroll;
        let before = extent(&ui);
        size.width = 172.0;
        assert!(paint(&mut ui, &docs, size) > initial / 2);
        assert!(extent(&ui) > before);

        ui.invalidate_layout();
        assert!(paint(&mut ui, &root(12), size) > 0);
        assert!(extent(&ui) < before);
    }

    #[test]
    fn layer_geometry_caches_are_separate_from_body_and_from_one_another() {
        let mut cache = LayoutCache {
            enabled: true,
            ..LayoutCache::default()
        };
        let mut canvas = Measurements::default();
        let limits = Size::new(250.0, 200.0);
        let first = Node::label().text("First");
        let second = Node::label().text("Another panel");

        let body = cache.lines(14, &first, limits.width, &mut canvas);
        cache.layer = Some(GlobalId::new(80));
        let one = cache.layer_size(&first, limits, &mut canvas);
        let first_layer = cache.lines(14, &first, limits.width, &mut canvas);
        assert!(!Rc::ptr_eq(&body, &first_layer));

        cache.layer = Some(GlobalId::new(81));
        let two = cache.layer_size(&second, limits, &mut canvas);
        assert!(two.width > one.width);
        assert!(!Rc::ptr_eq(
            &first_layer,
            &cache.lines(14, &second, limits.width, &mut canvas),
        ));

        let measured = canvas.0;
        cache.layer = Some(GlobalId::new(80));
        assert_eq!(cache.layer_size(&first, limits, &mut canvas), one);
        assert!(Rc::ptr_eq(
            &first_layer,
            &cache.lines(14, &first, limits.width, &mut canvas),
        ));
        assert_eq!(canvas.0, measured);
    }

    #[test]
    fn popup_intrinsic_width_follows_geometry_rules_during_a_press() {
        use crate::{Placement, PointerEvent, PointerPhase, Popup, Property, StyleRule, When};

        let root = Node::stack().child(
            Popup::new(
                GlobalId::new(80),
                0,
                Node::pressable().key(7).action(8).height(45.0).classes([
                    StyleRule::number(When::ALWAYS, Property::Width, 160.0),
                    StyleRule::number(When::PRESSED, Property::Width, 75.0),
                ]),
            )
            .placement(Placement::TopStart),
        );
        let mut ui = Ui::new();
        let mut canvas = Measurements::default();
        let mut width = |ui: &mut Ui| {
            ui.paint_frame(
                &root,
                Size::new(500.0, 240.0),
                Edges::default(),
                &mut canvas,
                true,
            );
            ui.hits.iter().find(|hit| hit.key == 7).unwrap().area.width
        };
        let press =
            |phase, time| Event::Pointer(PointerEvent::new(1, phase, Point::new(22.0, 25.0), time));
        assert_eq!(width(&mut ui), 160.0);
        assert!(ui.event(press(PointerPhase::Down, 10)).redraw);
        assert_eq!(width(&mut ui), 75.0);
        assert!(ui.event(press(PointerPhase::Up, 20)).redraw);
        assert_eq!(width(&mut ui), 160.0);
    }

    #[test]
    fn disclosure_frames_reuse_the_styled_tree_and_intrinsic_measurements() {
        use crate::Disclosure;

        let tree = |open| {
            Node::scroll_view().key(10).child(
                Disclosure::new(
                    11,
                    12,
                    13,
                    "Orders",
                    Node::column().children((0..64).map(|row| {
                        Node::label()
                            .text(alloc::format!("Production order {row}"))
                            .wrap(true)
                    })),
                )
                .open(open)
                .duration_ms(200),
            )
        };
        let closed = tree(false);
        let open = tree(true);
        let mut ui = Ui::new();
        let paint = |ui: &mut Ui, root: &Node| {
            let mut canvas = Measurements::default();
            ui.paint_frame(
                root,
                Size::new(360.0, 1600.0),
                Edges::default(),
                &mut canvas,
                true,
            );
            canvas.1
        };
        assert_eq!(paint(&mut ui, &closed), 0);
        ui.invalidate_layout();
        paint(&mut ui, &open);
        let styled = ui.prepared_tree.as_ref().unwrap().1.clone();
        ui.event(Event::Tick(100));
        let open_measurements = paint(&mut ui, &open);
        ui.event(Event::Tick(140));
        let moving_measurements = paint(&mut ui, &open);
        assert!(Rc::ptr_eq(&styled, &ui.prepared_tree.as_ref().unwrap().1));
        assert!(open_measurements >= 64);
        assert!(
            moving_measurements < open_measurements / 6,
            "measured {moving_measurements} times after {open_measurements} in the first frame"
        );
    }

    #[test]
    fn sidebar_animation_reuses_the_prepared_tree_and_fixed_rows() {
        use crate::CollapsibleSidebar;

        let tree = |open| {
            Node::row()
                .child(CollapsibleSidebar::new(1, 160.0, Node::view()).open(open))
                .child(
                    Node::scroll_view()
                        .key(2)
                        .flex(1.0)
                        .children((0..200).map(|row| {
                            Node::pressable()
                                .key(100 + row)
                                .width(200.0)
                                .height(24.0)
                                .child(
                                    Node::label()
                                        .text(alloc::format!("Производственная операция {row}"))
                                        .wrap(true),
                                )
                        })),
                )
        };
        let mut ui = Ui::new();
        let paint = |ui: &mut Ui, root: &Node| {
            let mut canvas = Measurements::default();
            ui.paint_frame(
                root,
                Size::new(700.0, 320.0),
                Edges::default(),
                &mut canvas,
                true,
            );
            canvas.0
        };
        let x = |ui: &Ui| ui.hits.iter().find(|hit| hit.key == 100).unwrap().area.x;
        paint(&mut ui, &tree(true));
        assert_eq!(x(&ui), 160.0);
        ui.invalidate_layout();
        let closing = tree(false);
        let first = paint(&mut ui, &closing);
        assert!(first > 0);
        let prepared = Rc::as_ptr(&ui.prepared_tree.as_ref().unwrap().1);
        ui.event(Event::Tick(80));
        assert!(paint(&mut ui, &closing) < first);
        assert_eq!(Rc::as_ptr(&ui.prepared_tree.as_ref().unwrap().1), prepared);
        assert!((0.0..160.0).contains(&x(&ui)));
        ui.event(Event::Tick(220));
        paint(&mut ui, &closing);
        assert_eq!(x(&ui), 0.0);
    }

    #[test]
    fn a_short_wrapping_label_uses_one_text_measurement() {
        let node = Node::label().text("Годные изделия").wrap(true);
        let mut canvas = Measurements::default();
        let lines = layout::lines(&node.text, 300.0, &node, &mut canvas);
        assert_eq!((lines.len(), canvas.0), (1, 1));
        assert!(layout::lines(&node.text, 80.0, &node, &mut canvas).len() > 1);
    }

    #[test]
    fn a_settled_size_transition_keeps_the_adaptive_sections_measured_while_scrolling() {
        use crate::{AdaptiveLayout, Animate, Transition};

        let rows = Node::column().children((0..250).map(|row| {
            Node::label()
                .height(24.0)
                .text(alloc::format!("Order {row}"))
        }));
        let root = Node::from(
            AdaptiveLayout::new(7, Node::view(), Node::view(), rows)
                .cover_height(80.0)
                .snap(false),
        )
        .width(250.0)
        .transition(Transition::new(Animate::Width, 200));
        let mut ui = Ui::new();
        let paint = |ui: &mut Ui| {
            let mut counter = Measurements::default();
            ui.paint_frame(
                &root,
                Size::new(250.0, 240.0),
                Edges::default(),
                &mut counter,
                true,
            );
            counter.0
        };
        assert!(paint(&mut ui) >= 250);
        assert!(
            ui.event(Event::Wheel {
                position: Point::new(50.0, 140.0),
                dx: 0.0,
                dy: 48.0,
            })
            .redraw
        );
        assert!(paint(&mut ui) < 5);
        assert!(
            ui.event(Event::Wheel {
                position: Point::new(50.0, 140.0),
                dx: 0.0,
                dy: -48.0,
            })
            .redraw
        );
        assert_eq!(paint(&mut ui), 0);
    }
}
