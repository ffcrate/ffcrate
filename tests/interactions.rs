use ffcrate::{
    ActionKind, Align, Animate, Canvas, Color, ColorRole, ContextMenu, Easing, Event, Gesture,
    GestureDetector, GesturePhase, ImageCrop, ImageFit, Inline, InlineImage, Key, MenuItem, Model,
    Modifiers, NavigationStack, Node, Point, PointerEvent, PointerPhase, Rect, RichCommand,
    RichDocument, Size, TextStyle, Track, Transition, Ui, WindowControl, WindowPlacement, view,
};

#[derive(Default)]
struct Recording {
    text: Vec<(Point, String)>,
    images: Vec<(Rect, ImageFit, ImageCrop)>,
    pictures: Vec<Rect>,
    picture_size: Option<Size>,
    blurs: Vec<(Rect, f32, u8)>,
    waves: Vec<(Rect, Color)>,
    fills: Vec<(Rect, Color)>,
    gradients: Vec<(Rect, Point, Point, f32)>,
    strokes: Vec<Vec<Point>>,
    transforms: Option<Vec<ffcrate::Affine>>,
    depth: usize,
}

#[test]
fn accessible_actions_use_visible_nodes_and_preserve_editing() {
    let root = Node::view()
        .accessible_name("Order")
        .child(
            Node::pressable()
                .key(301)
                .action(91)
                .height(30.0)
                .child(Node::label().text("Confirm order")),
        )
        .child(
            Node::input()
                .key(302)
                .action(92)
                .height(35.0)
                .text("old")
                .accessible_name("Reference"),
        )
        .child(
            Node::pressable()
                .key(303)
                .action(93)
                .height(30.0)
                .inert(true)
                .accessible_name("Hidden command"),
        );
    let mut ui = Ui::new();
    ui.paint(&root, Size::new(220.0, 100.0), &mut Recording::default());
    let button = ui
        .accessibility_tree()
        .iter()
        .find(|node| node.id == 301)
        .unwrap();
    assert_eq!(button.role, ffcrate::AccessibleRole::Button);
    assert_eq!(button.name, "Confirm order");
    assert_ne!(button.parent, 0);
    assert!(!ui.accessibility_tree().iter().any(|node| node.id == 303));
    let pressed = ui
        .accessibility_action(301, ffcrate::AccessibilityAction::Activate)
        .unwrap();
    assert_eq!(pressed.actions[0].id, 91);
    let changed = ui
        .accessibility_action(302, ffcrate::AccessibilityAction::SetValue("new".into()))
        .unwrap();
    assert_eq!(changed.actions[0].value, "new");
}

#[test]
fn a_focused_joined_input_highlights_the_rounded_group_outline() {
    let group = Node::from(
        ffcrate::InputGroup::new("Report search")
            .child(
                ffcrate::Field::new(41, 91, "Report name")
                    .height(36.0)
                    .control()
                    .flex(1.0),
            )
            .child(ffcrate::Button::new(42, 92, "Search")),
    );
    let size = Size::new(200.0, 40.0);
    let mut ui = Ui::new();
    ui.paint(&group, size, &mut Recording::default());
    assert!(ui.focus_widget(41, false));
    let mut canvas = Recording::default();
    ui.paint(&group, size, &mut canvas);
    let ring = canvas.strokes.iter().find(|path| path.len() == 21).unwrap();
    assert!(ring.iter().any(|p| p.x == 0.5));
    assert!(ring.iter().any(|p| p.y == 0.5));
    assert!(ring.iter().any(|p| p.x == size.width - 0.5));
    let focus = ColorRole::Focus.resolve(ffcrate::Theme::Dark);
    assert!(!canvas.fills.iter().any(|(_, color)| *color == focus));
}

#[test]
fn label_actions_are_independent_and_suspend_while_loading() {
    let label = |loading| {
        Node::from(
            ffcrate::Label::new("Order")
                .value("1042")
                .on_press(41, 91)
                .trailing_action(42, 92, "Copy order number", ffcrate::BuiltinIcon::Copy)
                .loading(loading),
        )
    };
    let size = Size::new(180.0, 40.0);
    let mut ui = Ui::new();
    ui.paint(&label(false), size, &mut Recording::default());
    for (key, action) in [(41, 91), (42, 92)] {
        assert!(ui.focus_widget(key, false));
        let response = ui.event(Event::Key {
            key: Key::Enter,
            modifiers: Modifiers::default(),
        });
        assert_eq!(response.actions.len(), 1);
        assert_eq!(response.actions[0].id, action);
    }
    ui.paint(&label(true), size, &mut Recording::default());
    assert!(!ui.focus_widget(41, false));
    assert!(!ui.focus_widget(42, false));
}

#[test]
fn native_disclosure_animates_intrinsic_height_in_both_directions() {
    let tree = |open| {
        Node::column()
            .child(
                ffcrate::Disclosure::new(
                    1001,
                    1002,
                    1003,
                    "Details",
                    Node::label().text("Contents").height(60.0),
                )
                .open(open)
                .duration_ms(200),
            )
            .child(Node::label().text("Following"))
    };
    let size = Size::new(240.0, 200.0);
    let closed = tree(false);
    let open = tree(true);
    let mut ui = Ui::new();
    let paint = |ui: &mut Ui, node: &Node| {
        let mut canvas = Recording::default();
        ui.paint(node, size, &mut canvas);
        canvas
            .text
            .iter()
            .find(|(_, text)| text == "Following")
            .unwrap()
            .0
            .y
    };
    let baseline = paint(&mut ui, &closed);
    assert_eq!(paint(&mut ui, &open), baseline);
    ui.event(Event::Tick(100));
    let opening = paint(&mut ui, &open);
    ui.event(Event::Tick(200));
    let expanded = paint(&mut ui, &open);
    assert!(baseline < opening && opening < expanded);
    assert_eq!(paint(&mut ui, &closed), expanded);
    ui.event(Event::Tick(300));
    let closing = paint(&mut ui, &closed);
    assert!(baseline < closing && closing < expanded);
    ui.event(Event::Tick(400));
    assert_eq!(paint(&mut ui, &closed), baseline);
}

#[test]
fn disclosure_indicator_reverses_without_resetting_and_respects_reduced_motion() {
    let panel = |open| {
        Node::from(
            ffcrate::Disclosure::new(1, 2, 3, "Details", Node::label().text("Contents"))
                .open(open)
                .duration_ms(200),
        )
    };
    let (closed, open) = (panel(false), panel(true));
    let mut ui = Ui::new();
    let paint = |ui: &mut Ui, node: &Node| {
        let mut canvas = Recording {
            transforms: Some(Vec::new()),
            ..Recording::default()
        };
        ui.paint(node, Size::new(240.0, 100.0), &mut canvas);
        canvas
            .transforms
            .unwrap()
            .last()
            .copied()
            .unwrap_or(ffcrate::Affine::IDENTITY)
    };
    assert_eq!(paint(&mut ui, &closed), ffcrate::Affine::IDENTITY);
    let trigger = ui
        .accessibility_tree()
        .iter()
        .find(|entry| entry.id == 1)
        .unwrap();
    assert_eq!(trigger.role, ffcrate::AccessibleRole::Button);
    assert_eq!(trigger.name, "Details");
    let activation = ui
        .accessibility_action(1, ffcrate::AccessibilityAction::Activate)
        .unwrap();
    assert_eq!(activation.actions[0].id, 3);
    paint(&mut ui, &open);
    ui.event(Event::Tick(60));
    let opening = paint(&mut ui, &open);
    assert!(opening.a > 0.0 && opening.a < 1.0 && opening.b > 0.0);
    assert_eq!(paint(&mut ui, &closed), opening);
    ui.event(Event::Tick(110));
    let closing = paint(&mut ui, &closed);
    assert!(closing.a > opening.a && closing.a < 1.0);

    ui.set_reduced_motion(true);
    assert!(paint(&mut ui, &open).b > 0.99);
    assert_eq!(paint(&mut ui, &closed), ffcrate::Affine::IDENTITY);
}

#[test]
fn keyboard_tab_selection_can_reach_a_tab_outside_the_scrollport() {
    use ffcrate::{Tab, Tabs, TabsWidth};
    let tree = Node::column().child(
        Tabs::new(
            1001,
            1002,
            "Reports",
            [
                Tab::new(
                    1010,
                    1011,
                    1,
                    "Production overview",
                    Node::label().text("Production"),
                ),
                Tab::new(1020, 1021, 2, "Disabled tab", Node::column()).enabled(false),
                Tab::new(
                    1030,
                    1031,
                    3,
                    "Inventory overview",
                    Node::label().text("Inventory"),
                ),
            ],
        )
        .width(TabsWidth::Scroll),
    );
    let mut ui = Ui::new();
    ui.paint(&tree, Size::new(150.0, 140.0), &mut Recording::default());
    assert!(ui.focus_widget(1010, false));
    let response = ui.event(Event::Key {
        key: Key::Right,
        modifiers: Modifiers::default(),
    });
    assert_eq!(ui.focused(), Some(1030));
    let selected = &response.actions[0];
    assert_eq!(
        (selected.id, selected.kind, selected.item),
        (1002, ActionKind::ItemPress, Some(3))
    );
    let mut canvas = Recording::default();
    ui.paint(&tree, Size::new(150.0, 140.0), &mut canvas);
    assert!(
        canvas
            .text
            .iter()
            .any(|(_, text)| text == "Inventory overview")
    );
}

#[test]
fn native_file_drop_routes_only_supported_files_inside_the_target() {
    let tree = Node::column().child(
        ffcrate::FileDropZone::new(1010, 1020, "Reports")
            .extensions(&["png"])
            .multiple(true),
    );
    let mut ui = Ui::new();
    ui.paint(&tree, Size::new(240.0, 180.0), &mut Recording::default());
    let hover = ui.track_file_drag(Some(Point::new(10.0, 10.0)));
    assert_eq!(hover, (true, true));
    let response = ui.event(Event::FilesDropped {
        position: Point::new(10.0, 10.0),
        files: vec!["/tmp/image.PNG".into(), "/tmp/skip.txt".into()],
    });
    assert!(response.redraw);
    let selected = &response.actions[0];
    assert_eq!(
        (selected.id, selected.target, selected.kind),
        (1020, 1010, ActionKind::FilesSelected)
    );
    assert_eq!(selected.files, ["/tmp/image.PNG"]);
    assert!(selected.selected_files()[0].is_photo());
    let outside = ui.event(Event::FilesDropped {
        position: Point::new(10.0, 140.0),
        files: selected.files.clone(),
    });
    assert!(outside.actions.is_empty());
}

#[test]
fn native_pin_pastes_a_bounded_code_without_exposing_the_masked_selection() {
    let tree = Node::column().child(ffcrate::PinInput::new(1010, 1020, "PIN", 4).masked(true));
    let mut ui = Ui::new();
    ui.paint(&tree, Size::new(240.0, 100.0), &mut Recording::default());
    assert!(ui.focus_widget(1010, false));
    let response = ui.event(Event::Paste(RichDocument::new().text("０1-٢３7")));
    assert_eq!(response.actions[0].value, "0123");
    let modifiers = Modifiers {
        shortcut: true,
        ..Modifiers::default()
    };
    ui.event(Event::Key {
        key: Key::A,
        modifiers,
    });
    assert!(
        ui.event(Event::Key {
            key: Key::C,
            modifiers
        })
        .clipboard
        .is_none()
    );
}

#[test]
fn password_field_conceals_unicode_and_blocks_copy() {
    let secret = "éщx";
    let tree = view! {
        <Field key={1050} action={1051} label="Password"
               value={secret} kind={ffcrate::InputKind::Password}/>
    };
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    ui.paint(&tree, Size::new(240.0, 100.0), &mut canvas);
    let field = ui
        .accessibility_tree()
        .iter()
        .find(|node| node.id == 1050)
        .unwrap();
    assert_eq!(field.role, ffcrate::AccessibleRole::Password);
    assert!(field.value.is_empty());
    assert!(canvas.text.iter().any(|(_, text)| text == "•••"));
    assert!(canvas.text.iter().all(|(_, text)| !text.contains(secret)));
    assert!(ui.focus_widget(1050, true));
    let copied = ui.event(Event::Key {
        key: Key::C,
        modifiers: Modifiers {
            shortcut: true,
            ..Modifiers::default()
        },
    });
    assert!(copied.clipboard.is_none());
    let replacement = ui.event(Event::Paste(RichDocument::new().text("another")));
    assert_eq!(replacement.actions[0].value, "another");
}

#[test]
fn single_line_input_centers_value_and_placeholder_within_the_field() {
    let value = Node::input()
        .key(41)
        .font_size(14.0)
        .height(36.0)
        .padding_xy(10.0, 5.0)
        .text("07:45");
    let placeholder = Node::input()
        .key(42)
        .font_size(14.0)
        .height(36.0)
        .padding_xy(10.0, 5.0)
        .placeholder("HH:MM");
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    ui.paint(
        &Node::view().children([value, placeholder]),
        Size::new(110.0, 72.0),
        &mut canvas,
    );
    assert!(
        canvas
            .text
            .iter()
            .any(|(point, text)| *point == Point::new(10.0, 8.5) && text == "07:45")
    );
    assert!(
        canvas
            .text
            .iter()
            .any(|(point, text)| *point == Point::new(10.0, 44.5) && text == "HH:MM")
    );
}

#[test]
fn a_translated_stack_child_keeps_its_size_and_only_responds_inside_the_viewport() {
    let color = Color::rgb(44, 108, 163);
    for offset in [-80.0, -135.0] {
        let root = Node::row()
            .child(
                Node::pressable()
                    .key(10)
                    .action(12)
                    .width(60.0)
                    .height(36.0),
            )
            .child(
                Node::row().width(150.0).height(36.0).child(
                    Node::stack()
                        .width(480.0)
                        .height(36.0)
                        .flex_shrink(0.0)
                        .child(
                            Node::pressable()
                                .key(20)
                                .action(22)
                                .width(300.0)
                                .height(32.0)
                                .translate(offset, 0.0)
                                .background(color),
                        ),
                ),
            );
        let mut ui = Ui::new();
        let mut canvas = Recording::default();
        ui.paint(&root, Size::new(260.0, 100.0), &mut canvas);
        assert!(
            canvas
                .fills
                .contains(&(Rect::new(60.0 + offset, 0.0, 300.0, 32.0), color))
        );

        for (x, expected) in [(30.0, Some(12)), (207.0, Some(22)), (230.0, None)] {
            ui.event(Event::Pointer(point(1, PointerPhase::Down, x, 16.0, 1)));
            let release = ui.event(Event::Pointer(point(1, PointerPhase::Up, x, 16.0, 2)));
            assert_eq!(release.actions.first().map(|action| action.id), expected);
        }
    }
}

#[test]
fn tooltip_waits_for_its_configured_hover_delay() {
    let root = Node::column()
        .child(
            Node::pressable()
                .key(40)
                .width(110.0)
                .height(40.0)
                .text("Target"),
        )
        .child(ffcrate::Tooltip::new(ffcrate::GlobalId::new(41), 40, "Details").delay_ms(30));
    let mut ui = Ui::new();
    let painted = |ui: &mut Ui| {
        let mut canvas = Recording::default();
        ui.paint(&root, Size::new(220.0, 160.0), &mut canvas);
        canvas.text.iter().any(|(_, text)| text == "Details")
    };
    assert!(!painted(&mut ui));
    ui.event(Event::Pointer(point(
        1,
        PointerPhase::Move,
        20.0,
        20.0,
        100,
    )));
    assert!(!painted(&mut ui));
    ui.event(Event::Tick(129));
    assert!(!painted(&mut ui));
    assert!(ui.event(Event::Tick(130)).redraw);
    assert!(painted(&mut ui));
    ui.event(Event::Pointer(point(
        1,
        PointerPhase::Move,
        180.0,
        100.0,
        140,
    )));
    assert!(!painted(&mut ui));
}

#[test]
fn wheel_observers_receive_both_axes_without_disabling_native_scrolling() {
    let root = Node::scroll_view()
        .key(80)
        .child(Node::view().key(81).height(200.0).on_gesture(
            Gesture::WHEEL,
            GesturePhase::Changed,
            82,
        ));
    let mut ui = Ui::new();
    ui.paint(&root, Size::new(220.0, 100.0), &mut Recording::default());
    let response = ui.event(Event::Wheel {
        position: Point::new(50.0, 55.0),
        dx: 60.0,
        dy: 30.0,
    });
    assert!(response.redraw);
    assert_eq!(response.actions.len(), 1);
    let action = &response.actions[0];
    assert_eq!(action.id, 82);
    assert_eq!(action.gesture.unwrap().delta, Point::new(60.0, 30.0));
}

#[test]
fn a_control_wheel_target_gets_zoom_without_scrolling_the_list() {
    let root = Node::scroll_view().key(80).child(
        Node::column()
            .child(Node::view().height(100.0).on_gesture(
                Gesture::WHEEL_ZOOM,
                GesturePhase::Changed,
                82,
            ))
            .child(Node::view().height(100.0)),
    );
    let mut ui = Ui::new();
    ui.paint(&root, Size::new(220.0, 180.0), &mut Recording::default());
    let zoom = |y| {
        let mut gesture = ffcrate::GestureEvent::new(
            Gesture::WHEEL_ZOOM,
            GesturePhase::Changed,
            Point::new(50.0, y),
        );
        gesture.delta = Point::new(0.0, 25.0);
        Event::TrackpadGesture(gesture)
    };
    let response = ui.event(zoom(55.0));
    assert!(!response.redraw);
    assert_eq!(response.actions[0].id, 82);

    let response = ui.event(zoom(145.0));
    assert!(response.actions.is_empty());
    assert!(response.redraw);
}

#[test]
fn adaptive_sheet_exposes_the_cover_until_it_reaches_the_header() {
    use ffcrate::AdaptiveLayout;

    let cover = Node::view().child(Node::spacer().height(58.0)).child(
        Node::pressable()
            .key(81)
            .action(101)
            .height(30.0)
            .text("Cover action"),
    );
    let header = Node::pressable()
        .key(82)
        .action(102)
        .child(Node::label().text("Header action"));
    let rows = Node::view()
        .children((1..20).map(|row| Node::label().text(format!("Row {row}")).height(24.0)));
    let root = Node::from(
        AdaptiveLayout::new(83, cover, header, rows)
            .header_height(36.0)
            .cover_height(128.0),
    );
    let mut ui = Ui::new();
    let click = |ui: &mut Ui, y, clock| {
        ui.event(Event::Pointer(point(1, PointerPhase::Down, 25.0, y, clock)));
        ui.event(Event::Pointer(point(
            1,
            PointerPhase::Up,
            25.0,
            y,
            clock + 8,
        )))
        .actions
    };
    let size = Size::new(220.0, 200.0);
    ui.paint(&root, size, &mut Recording::default());
    assert_eq!(click(&mut ui, 70.0, 1)[0].id, 101);
    assert!(
        ui.event(Event::Wheel {
            position: Point::new(25.0, 158.0),
            dx: 0.0,
            dy: 100.0
        })
        .redraw
    );
    ui.paint(&root, size, &mut Recording::default());
    assert!(!ui.focus_widget(81, false));
    assert!(click(&mut ui, 70.0, 21).is_empty());
    assert_eq!(click(&mut ui, 15.0, 41)[0].id, 102);
}

#[test]
fn a_focused_adaptive_sheet_preserves_the_cover_when_scrolled_back() {
    let cover = Node::view()
        .background(Color::rgb(127, 64, 36))
        .child(Node::spacer().height(55.0))
        .child(
            Node::pressable()
                .key(81)
                .action(101)
                .height(30.0)
                .child(Node::label().text("Cover action")),
        );
    let root = Node::from(
        ffcrate::AdaptiveLayout::new(
            83,
            cover,
            Node::label().text("Header"),
            Node::spacer().height(450.0),
        )
        .header_height(36.0)
        .cover_height(128.0),
    );
    let mut ui = Ui::new();
    let size = Size::new(220.0, 200.0);
    let mut canvas = Recording::default();
    ui.paint(&root, size, &mut canvas);
    // Touch the sheet, then scroll it up and back without focusing a different control.
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 30.0, 145.0, 0)));
    ui.event(Event::Pointer(point(
        1,
        PointerPhase::Move,
        30.0,
        44.0,
        120,
    )));
    ui.event(Event::Pointer(point(1, PointerPhase::Up, 30.0, 44.0, 130)));
    ui.paint(&root, size, &mut canvas);
    ui.event(Event::Wheel {
        position: Point::new(30.0, 158.0),
        dx: 0.0,
        dy: -150.0,
    });
    let mut canvas = Recording::default();
    ui.paint(&root, size, &mut canvas);
    let focus = ColorRole::Focus.resolve(ffcrate::Theme::default());
    assert!(
        !canvas
            .fills
            .contains(&(Rect::new(0.0, 0.0, 220.0, 200.0), focus))
    );
    assert!(canvas.text.iter().any(|(_, value)| value == "Cover action"));
    ui.event(Event::Pointer(point(
        2,
        PointerPhase::Down,
        30.0,
        70.0,
        200,
    )));
    let response = ui.event(Event::Pointer(point(2, PointerPhase::Up, 30.0, 70.0, 210)));
    assert_eq!(response.actions[0].id, 101);
}

#[cfg(all(feature = "dimensions", feature = "orientation"))]
#[test]
fn media_panel_animates_from_the_last_drag_frame() {
    use ffcrate::{Edges, GlobalId, MediaKind, MediaPanel, MediaPosition, Orientation};

    let size = Size::new(360.0, 480.0);
    let color = Color::rgb(21, 83, 123);
    let node = |mode, drag| {
        let panel =
            MediaPanel::new(GlobalId::new(901), MediaKind::Floating, mode).drag_offset(drag);
        let layout = panel.layout(size, Edges::all(8.0), Orientation::default());
        panel.render_with_controls(
            layout,
            Node::view(),
            Node::view().background(color),
            Node::view(),
        )
    };
    let draw = |ui: &mut Ui, node: &Node| {
        let mut canvas = Recording::default();
        ui.paint(node, size, &mut canvas);
        canvas
            .fills
            .into_iter()
            .find(|(_, painted)| *painted == color)
            .unwrap()
            .0
    };
    let mut ui = Ui::new();
    let mini = node(MediaPosition::Mini, None);
    let tracked = node(MediaPosition::Mini, Some(-80.0));
    let mid = node(MediaPosition::Mid, None);
    let initial = draw(&mut ui, &mini);
    let dragged = draw(&mut ui, &tracked);
    assert!(dragged.y < initial.y && dragged.width > initial.width);
    assert!(!ui.event(Event::Tick(32)).redraw);
    assert_eq!(draw(&mut ui, &mid), dragged);
    assert!(ui.event(Event::Tick(142)).redraw);
    let moving = draw(&mut ui, &mid);
    ui.event(Event::Tick(320));
    let settled = draw(&mut ui, &mid);
    assert!(settled.y < moving.y && moving.y < dragged.y);
    assert!(settled.width > moving.width && moving.width > dragged.width);
    ui.set_reduced_motion(true);
    assert_eq!(draw(&mut ui, &mini), initial);
}

#[test]
fn a_moving_pan_handle_receives_release_outside_the_clip() {
    let size = Size::new(150.0, 120.0);
    let root = |y| {
        Node::stack().child(
            Node::view()
                .key(903)
                .width(100.0)
                .height(36.0)
                .translate(0.0, y)
                .on_gesture(Gesture::PAN, GesturePhase::Ended, 904),
        )
    };
    let mut ui = Ui::new();
    ui.paint(&root(70.0), size, &mut Recording::default());
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 30.0, 91.0, 0)));
    ui.event(Event::Pointer(point(
        1,
        PointerPhase::Move,
        30.0,
        111.0,
        18,
    )));
    ui.paint(&root(126.0), size, &mut Recording::default());
    let release = ui.event(Event::Pointer(point(1, PointerPhase::Up, 30.0, 135.0, 28)));
    assert_eq!(release.actions[0].id, 904);
    assert_eq!(
        release.actions[0].gesture.unwrap().phase,
        GesturePhase::Ended
    );
}

#[test]
fn touching_a_flinging_list_stops_it_without_pressing_a_row() {
    for profile in [ffcrate::ScrollPhysics::Ios, ffcrate::ScrollPhysics::Android] {
        let scene = Node::scroll_view()
            .key(99)
            .height(120.0)
            .children((1..=60).map(|row| {
                Node::pressable()
                    .key(100 + row)
                    .action(100 + row)
                    .height(32.0)
                    .child(Node::label().text(format!("Entry {row:02}")))
            }));
        let mut ui = Ui::new();
        ui.set_scroll_physics(profile);
        let size = Size::new(200.0, 120.0);
        let paint = |ui: &mut Ui| {
            let mut canvas = Recording::default();
            ui.paint(&scene, size, &mut canvas);
            canvas.text
        };
        let pointer = |phase, y, time| Event::Pointer(point(1, phase, 30.0, y, time));
        paint(&mut ui);
        ui.event(pointer(PointerPhase::Down, 92.0, 0));
        ui.event(pointer(PointerPhase::Move, 72.0, 18));
        ui.event(pointer(PointerPhase::Move, 49.0, 38));
        assert!(
            ui.event(pointer(PointerPhase::Up, 49.0, 41))
                .actions
                .is_empty()
        );
        let released = paint(&mut ui);
        assert!(ui.event(Event::Tick(145)).redraw);
        let moving = paint(&mut ui);
        assert_ne!(moving, released);

        ui.event(pointer(PointerPhase::Down, 46.0, 152));
        assert!(
            ui.event(pointer(PointerPhase::Up, 46.0, 166))
                .actions
                .is_empty()
        );
        ui.event(Event::Tick(250));
        assert_eq!(paint(&mut ui), moving);
    }
}

#[test]
fn a_touch_drag_keeps_its_scroll_view_after_the_original_row_is_clipped() {
    let scene = Node::column().child(Node::spacer().height(50.0)).child(
        Node::scroll_view()
            .key(99)
            .height(120.0)
            .children((1..=60).map(|row| {
                Node::pressable()
                    .key(100 + row)
                    .action(100 + row)
                    .height(32.0)
                    .child(Node::label().text(format!("Row {row}")))
            })),
    );
    for profile in [ffcrate::ScrollPhysics::Ios, ffcrate::ScrollPhysics::Android] {
        let mut ui = Ui::new();
        ui.set_scroll_physics(profile);
        let paint = |ui: &mut Ui| {
            let mut canvas = Recording::default();
            ui.paint(&scene, Size::new(200.0, 180.0), &mut canvas);
            canvas.text
        };
        paint(&mut ui);
        for (phase, y, time) in [
            (PointerPhase::Down, 75.0, 0),
            (PointerPhase::Move, 38.0, 19),
            (PointerPhase::Move, 15.0, 32),
        ] {
            ui.event(Event::Pointer(point(1, phase, 30.0, y, time)));
            paint(&mut ui);
        }
        let released = ui.event(Event::Pointer(point(1, PointerPhase::Up, 30.0, 15.0, 34)));
        assert!(released.actions.is_empty());
        let at_release = paint(&mut ui);
        assert!(ui.event(Event::Tick(90)).redraw);
        assert_ne!(at_release, paint(&mut ui));
    }
}

#[test]
fn overlay_scrollbars_capture_the_thumb_and_fade_for_each_profile() {
    let scene = Node::scroll_view()
        .key(99)
        .children((1..=30).map(|row| Node::label().text(format!("Row {row:02}")).height(32.0)));
    for profile in [
        ffcrate::ScrollPhysics::Direct,
        ffcrate::ScrollPhysics::Ios,
        ffcrate::ScrollPhysics::Android,
    ] {
        let mut ui = Ui::new();
        ui.set_scroll_physics(profile);
        let paint = |ui: &mut Ui| {
            let mut canvas = Recording::default();
            ui.paint(&scene, Size::new(200.0, 120.0), &mut canvas);
            canvas
        };
        let thumb = |canvas: &Recording| {
            canvas
                .fills
                .iter()
                .find(|(rect, _)| rect.x + rect.width * 0.5 == 191.0 && rect.width == 5.0)
                .map(|(_, color)| color.a)
        };
        assert_eq!(thumb(&paint(&mut ui)), None);
        ui.event(Event::Wheel {
            position: Point::new(30.0, 45.0),
            dx: 0.0,
            dy: 24.0,
        });
        assert_eq!(thumb(&paint(&mut ui)), Some(104));
        let pointer = |phase, x, y, clock| Event::Pointer(point(1, phase, x, y, clock));
        ui.event(pointer(PointerPhase::Down, 195.0, 15.0, 30));
        ui.event(pointer(PointerPhase::Move, 100.0, 118.0, 45));
        ui.event(pointer(PointerPhase::Up, 100.0, 118.0, 50));
        let after = paint(&mut ui);
        assert!(after.text.iter().any(|(_, text)| text == "Row 30"));
        assert_eq!(thumb(&after), Some(104));
        assert!(ui.event(Event::Tick(675)).redraw);
        assert_eq!(thumb(&paint(&mut ui)), Some(52));
        assert!(ui.event(Event::Tick(805)).redraw);
        assert_eq!(thumb(&paint(&mut ui)), None);
        assert!(!ui.event(Event::Tick(830)).redraw);
    }
}

#[test]
fn the_permanent_scrollbar_reserves_space_and_drags_without_hover() {
    let row_tint = Color::rgb(27, 49, 71);
    let scene = Node::scroll_view()
        .key(99)
        .scrollbar(ffcrate::ScrollbarVisibility::Always)
        .children((1..=30).map(|row| {
            Node::label()
                .text(format!("Row {row:02}"))
                .height(32.0)
                .background(row_tint)
        }));
    let mut ui = Ui::new();
    let paint = |ui: &mut Ui| {
        let mut canvas = Recording::default();
        ui.paint(&scene, Size::new(200.0, 120.0), &mut canvas);
        canvas
    };
    ui.event(Event::Tick(1_000));
    let idle = paint(&mut ui);
    let row = idle
        .fills
        .iter()
        .find(|(_, color)| *color == row_tint)
        .unwrap()
        .0;
    let thumb = idle
        .fills
        .iter()
        .find(|(rect, color)| rect.width == 5.0 && color.a == 104)
        .unwrap()
        .0;
    let track = idle
        .fills
        .iter()
        .find(|(rect, color)| rect.width == 11.0 && color.a == 20)
        .unwrap()
        .0;
    assert!(row.x + row.width <= thumb.x);
    assert_eq!(track.x + track.width * 0.5, thumb.x + thumb.width * 0.5);

    let x = thumb.x + thumb.width / 2.0;
    let y = thumb.y + thumb.height / 2.0;
    ui.event(Event::Pointer(point(1, PointerPhase::Down, x, y, 1_010)));
    ui.event(Event::Pointer(point(
        1,
        PointerPhase::Move,
        x,
        118.0,
        1_030,
    )));
    ui.event(Event::Pointer(point(1, PointerPhase::Up, x, 118.0, 1_040)));
    assert!(paint(&mut ui).text.iter().any(|(_, text)| text == "Row 30"));

    ui.event(Event::Pointer(point(
        1,
        PointerPhase::Move,
        80.0,
        88.0,
        1_060,
    )));
    ui.event(Event::Tick(2_000));
    assert!(
        paint(&mut ui)
            .fills
            .iter()
            .any(|(rect, color)| rect.width == 5.0 && color.a == 104)
    );
}

#[test]
fn navigation_preserves_editor_and_scroll_state_until_an_entry_is_removed() {
    let mut model = Model::default();
    let mut stack = NavigationStack::load(&model, 9, "orders", "Order: черновик");
    let draw = |stack: &NavigationStack| {
        stack.render(|screen| {
            Node::column()
                .child(
                    Node::text_area()
                        .height(44.0)
                        .key(screen.key(1))
                        .action(1)
                        .document(RichDocument::new().text("initial")),
                )
                .child(
                    Node::scroll_view()
                        .height(60.0)
                        .key(screen.key(2))
                        .children(
                            (1..12).map(|row| Node::label().text(row.to_string()).height(20.0)),
                        ),
                )
        })
    };
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    let size = Size::new(250.0, 130.0);
    ui.paint(&draw(&stack), size, &mut canvas);
    let root = stack.current().key(1);
    let updated = RichDocument::from_markdown("**saved**");
    ui.edit_rich(root, RichCommand::ReplaceDocument(updated.clone()));
    ui.event(Event::Wheel {
        position: Point::new(20.0, 67.0),
        dx: 0.0,
        dy: 100.0,
    });

    let detail = stack.push(&mut model, "Order: черновик").clone();
    assert_ne!(detail.key(1), root);
    detail.set(&mut model, "draft", "second visit");
    canvas.text.clear();
    ui.paint(&draw(&stack), size, &mut canvas);
    assert!(canvas.text.iter().any(|(_, text)| text == "1"));
    assert_eq!(ui.document(detail.key(1)).unwrap().plain_text(), "initial");
    assert_eq!(ui.document(root), Some(&updated));
    assert!(ui.focused().is_none());

    let mut restored = NavigationStack::load(&model, 9, "orders", "Order: черновик");
    assert_eq!(restored.current().get(&model, "draft"), "second visit");
    assert_eq!(
        NavigationStack::load(&model, 10, "orders", "Order: черновик")
            .entries()
            .len(),
        1
    );
    assert!(restored.pop(&mut model));
    canvas.text.clear();
    ui.paint(&draw(&restored), size, &mut canvas);
    assert!(canvas.text.iter().any(|(_, text)| text == "6"));
    assert!(!canvas.text.iter().any(|(_, text)| text == "1"));
    assert!(ui.document(detail.key(1)).is_none());
    assert_eq!(detail.get(&model, "draft"), "");
    assert_eq!(ui.document(root), Some(&updated));
    ui.edit_rich(root, RichCommand::Undo);
    assert_eq!(ui.document(root).unwrap().plain_text(), "initial");
    assert!(!restored.pop(&mut model));
    let replacement = restored.replace(&mut model, "replacement");
    assert_ne!(replacement.key(1), root);
    ui.paint(&draw(&restored), size, &mut canvas);
    assert!(ui.document(root).is_none());
}

impl Canvas for Recording {
    fn push_transform(&mut self, transform: ffcrate::Affine) -> bool {
        if let Some(transforms) = &mut self.transforms {
            transforms.push(transform);
            return true;
        }
        false
    }

    fn linear_gradient(&mut self, area: Rect, _: f32, gradient: ffcrate::GradientPaint<'_>) {
        self.gradients
            .push((area, gradient.start, gradient.end, gradient.opacity));
    }
    fn stroke_path(&mut self, points: &[Point], _: f32, _: Color) {
        self.strokes.push(points.to_vec());
    }
    fn fill(&mut self, bounds: Rect, color: Color, _: f32) {
        self.fills.push((bounds, color));
    }
    fn ellipse(&mut self, area: Rect, color: Color) {
        self.waves.push((area, color));
    }
    fn text(&mut self, where_: Point, text: &str, _: &str, _: f32, _: bool, _: Color) {
        self.text.push((where_, text.to_owned()));
    }
    fn measure_text(&mut self, text: &str, _: &str, _: f32, _: bool) -> f32 {
        text.chars().count() as f32 * 8.0
    }
    fn image_size(&mut self, _: &str) -> Option<Size> {
        self.picture_size
    }
    fn image(&mut self, rect: Rect, _: &str, _: ImageFit) {
        self.pictures.push(rect);
    }
    fn backdrop_blur(&mut self, rect: Rect, radius: f32, corners: f32, tint: Color) {
        self.blurs.push((rect, radius, tint.a));
        self.fill(rect, tint, corners);
    }
    fn cropped_image(&mut self, rect: Rect, _: &str, fit: ImageFit, crop: ImageCrop) {
        self.images.push((rect, fit, crop));
    }
    fn push_clip(&mut self, _: Rect) {
        self.depth += 1;
    }
    fn pop_clip(&mut self) {
        self.depth -= 1;
    }
}

#[test]
fn scroll_padding_moves_with_the_rows_and_the_edges_show_remaining_content() {
    use ffcrate::{Edges, ScrollEdgeFade};
    let scene = Node::scroll_view()
        .key(410)
        .content_padding(Edges::axes(10.0, 12.0))
        .scroll_edge_fade(ScrollEdgeFade::new(16.0))
        .children((0..4).map(|i| Node::label().height(30.0).text(format!("Line {i}"))));
    let mut ui = Ui::new();
    let paint = |ui: &mut Ui| {
        let mut canvas = Recording::default();
        ui.paint(&scene, Size::new(150.0, 80.0), &mut canvas);
        canvas
    };
    let start = paint(&mut ui);
    assert_eq!(start.text[0].0, Point::new(10.0, 12.0));
    assert_eq!(start.gradients[0].0, Rect::new(0.0, 64.0, 150.0, 16.0));
    assert_eq!(start.gradients.len(), 1);

    let wheel = |dy| Event::Wheel {
        position: Point::new(70.0, 40.0),
        dx: 0.0,
        dy,
    };
    ui.event(wheel(17.0));
    let middle = paint(&mut ui);
    assert_eq!(middle.text[0].0, Point::new(10.0, -5.0));
    assert_eq!(middle.gradients[0].0, Rect::new(0.0, 0.0, 150.0, 16.0));
    assert_eq!(middle.gradients.len(), 2);

    ui.event(wheel(100.0));
    let end = paint(&mut ui);
    assert_eq!(end.text.last().unwrap().0, Point::new(10.0, 38.0));
    assert_eq!(end.gradients.len(), 1);
    assert_eq!(end.gradients[0].0.y, 0.0);
}

#[cfg(feature = "i18n")]
#[test]
fn rtl_moves_inline_items_and_keeps_their_actions_and_tab_order() {
    use ffcrate::Button;
    use ffcrate::i18n::TextDirection;

    let tree = Node::row()
        .reading_direction(TextDirection::Rtl)
        .gap(8.0)
        .children([
            Node::from(Button::new(1, 101, "حفظ")).width(70.0),
            Node::from(Button::new(2, 102, "إلغاء")).width(70.0),
        ]);
    let mut canvas = Recording::default();
    let mut ui = Ui::new();
    ui.paint(&tree, Size::new(200.0, 40.0), &mut canvas);
    let (save, _) = canvas
        .text
        .iter()
        .find(|(_, label)| label == "حفظ")
        .unwrap();
    let (cancel, _) = canvas
        .text
        .iter()
        .find(|(_, label)| label == "إلغاء")
        .unwrap();
    assert!(save.x > cancel.x);
    ui.event(Event::Key {
        key: Key::Tab,
        modifiers: Modifiers::default(),
    });
    assert_eq!(ui.focused(), Some(1));
    let at = Point::new(save.x + 2.0, save.y + 4.0);
    ui.event(Event::Pointer(PointerEvent::new(
        1,
        PointerPhase::Down,
        at,
        2,
    )));
    let response = ui.event(Event::Pointer(PointerEvent::new(
        1,
        PointerPhase::Up,
        at,
        3,
    )));
    assert_eq!(response.actions[0].id, 101);
}

#[test]
fn vector_draw_uses_length_and_reduced_motion_shows_the_final_outline() {
    use ffcrate::{Easing, Timing, Vector, VectorPath};
    let size = Size::new(20.0, 20.0);
    let path = VectorPath::new([
        Point::new(0.0, 0.0),
        Point::new(20.0, 0.0),
        Point::new(20.0, 10.0),
    ]);
    let node = Node::from(
        Vector::new(size)
            .paths([path])
            .draw(Timing::new(100).easing(Easing::Linear)),
    );
    let mut canvas = Recording::default();
    let mut ui = Ui::new();
    ui.paint(&node, size, &mut canvas);
    assert!(canvas.strokes.is_empty());
    assert!(ui.event(Event::Tick(50)).redraw);
    ui.paint(&node, size, &mut canvas);
    assert_eq!(
        canvas.strokes[0],
        [Point::new(0.0, 0.0), Point::new(15.0, 0.0)]
    );
    ui.set_reduced_motion(true);
    canvas.strokes.clear();
    ui.paint(&node, size, &mut canvas);
    assert_eq!(canvas.strokes[0].last(), Some(&Point::new(20.0, 10.0)));
}

#[test]
fn native_portal_preserves_unkeyed_child_identity_focus_and_undo() {
    use ffcrate::{GlobalId, Layer, Portal};

    let editor = || {
        Portal::new(
            GlobalId::new(129),
            Node::column().width(165.0).child(
                Node::text_area()
                    .height(48.0)
                    .action(92)
                    .document(RichDocument::new().text("draft")),
            ),
        )
    };
    let mut canvas = Recording::default();
    let mut ui = Ui::new();
    let size = Size::new(360.0, 230.0);
    ui.paint(&Node::column().child(editor()), size, &mut canvas);
    ui.event(Event::Key {
        key: Key::Tab,
        modifiers: Modifiers::default(),
    });
    let key = ui.focused().expect("the anonymous editor is focused");
    let draft = RichDocument::new().text("kept through moves");
    ui.edit_rich(key, RichCommand::ReplaceDocument(draft.clone()));
    let moved = Node::row().child(Node::column().child(editor().layer(Layer::centered())));
    ui.paint(&moved, size, &mut canvas);
    assert_eq!(ui.focused(), Some(key));
    assert_eq!(ui.document(key), Some(&draft));
    let returned = Node::row()
        .child(Node::spacer().width(42.0))
        .child(editor());
    ui.paint(&returned, size, &mut canvas);
    assert_eq!(ui.focused(), Some(key));
    assert_eq!(ui.document(key), Some(&draft));
    ui.edit_rich(key, RichCommand::Undo);
    assert_eq!(ui.document(key).unwrap().plain_text(), "draft");
}

#[test]
fn native_modal_traps_tab_and_restores_the_opener() {
    use ffcrate::{Button, Dialog, GlobalId};

    let inline = || Node::column().child(Button::new(201, 51, "Open"));
    let mut canvas = Recording::default();
    let mut ui = Ui::new();
    let size = Size::new(360.0, 230.0);
    ui.paint(&inline(), size, &mut canvas);
    assert!(ui.focus_widget(201, false));
    let dialog = Dialog::new(
        GlobalId::new(202),
        "Dialog",
        Node::column()
            .width(150.0)
            .child(Button::new(203, 53, "Close"))
            .child(Button::new(204, 54, "Confirm")),
    )
    .on_dismiss(53);
    ui.paint(&inline().child(dialog), size, &mut canvas);
    assert_eq!(ui.focused(), Some(203));
    let tab = || Event::Key {
        key: Key::Tab,
        modifiers: Modifiers::default(),
    };
    ui.event(tab());
    assert_eq!(ui.focused(), Some(204));
    ui.event(tab());
    assert_eq!(ui.focused(), Some(203));
    let dismiss = ui.event(Event::Key {
        key: Key::Escape,
        modifiers: Modifiers::default(),
    });
    assert_eq!(dismiss.actions[0].id, 53);
    ui.paint(&inline(), size, &mut canvas);
    assert_eq!(ui.focused(), Some(201));
}

#[test]
fn select_search_and_keyboard_keep_the_input_active_during_multi_select() {
    use ffcrate::{Select, SelectOption, SelectState, WindowCommand};

    let options = [
        SelectOption::new(0, "Cutting"),
        SelectOption::new(1, "Офсет 01").enabled(false),
        SelectOption::new(2, "Офсет 02"),
        SelectOption::new(3, "Офсет 03"),
    ];
    let select = Select::new(505, 506, "Lines", &options)
        .multiple(true)
        .searchable(true);
    let mut state = SelectState::default();
    state.set_selected([0]);
    let mut commands = Vec::new();
    let mut canvas = Recording::default();
    let mut ui = Ui::new();
    let size = Size::new(380.0, 260.0);
    let key = |key| Event::Key {
        key,
        modifiers: Modifiers::default(),
    };
    ui.paint(&select.render(&state), size, &mut canvas);
    assert!(ui.focus_widget(505, false));
    assert!(select.update(
        &mut state,
        &ui.event(key(Key::Down)).actions[0],
        &mut commands
    ));
    assert!(state.is_open());
    let WindowCommand::FocusWidget { target: search, .. } = commands.pop().unwrap() else {
        panic!("opening should focus search");
    };
    ui.paint(&select.render(&state), size, &mut canvas);
    assert!(ui.focus_widget(search, false));
    for event in [Event::Text("ОФСЕТ".into()), key(Key::Down), key(Key::Enter)] {
        assert!(select.update(&mut state, &ui.event(event).actions[0], &mut commands));
        ui.paint(&select.render(&state), size, &mut canvas);
    }
    assert_eq!(state.selected(), &[0, 3]);
    assert_eq!(state.query(), "ОФСЕТ");
    assert_eq!(ui.focused(), Some(search));
    assert!(select.update(
        &mut state,
        &ui.event(key(Key::Escape)).actions[0],
        &mut commands
    ));
    assert!(!state.is_open());
    assert!(matches!(
        commands.last(),
        Some(WindowCommand::FocusWidget { target: 505, .. })
    ));
}

#[test]
fn controlled_fields_apply_external_values_without_remounting() {
    use ffcrate::{Field, InputKind};

    let render = |value| {
        Node::column().child(
            Field::new(41, 42, "Date")
                .kind(InputKind::Date)
                .value(value),
        )
    };
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    let size = Size::new(240.0, 90.0);
    ui.paint(&render(""), size, &mut canvas);
    assert!(ui.focus_widget(41, false));
    ui.paint(&render("2026-11-21"), size, &mut canvas);
    assert_eq!(ui.focused(), Some(41));
    assert!(canvas.text.iter().any(|(_, value)| value == "2026-11-21"));
    let submit = ui.event(Event::Key {
        key: Key::Enter,
        modifiers: Modifiers::default(),
    });
    assert_eq!(submit.actions[0].value, "2026-11-21");
}

#[test]
fn keyboard_and_pointer_emit_the_item_of_a_pressable() {
    use ffcrate::Checkbox;

    let node = Node::from(Checkbox::new(6, 7, "Select row", false)).action_item(0);
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    ui.paint(&node, Size::new(160.0, 35.0), &mut canvas);
    assert!(ui.focus_widget(6, false));
    let keyboard = ui.event(Event::Key {
        key: Key::Space,
        modifiers: Modifiers::default(),
    });
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 12.0, 12.0, 20)));
    let pointer = ui.event(Event::Pointer(point(1, PointerPhase::Up, 12.0, 12.0, 30)));
    for response in [keyboard, pointer] {
        let action = &response.actions[0];
        assert_eq!(
            (action.id, action.target, action.kind, action.item),
            (7, 6, ActionKind::ItemPress, Some(0))
        );
    }
}

#[test]
fn keyboard_and_pointer_report_the_launcher_bounds() {
    let node = Node::column()
        .padding_edges(ffcrate::Edges {
            left: 12.0,
            top: 10.0,
            ..ffcrate::Edges::default()
        })
        .child(Node::pressable().key(6).action(7).width(90.0).height(30.0));
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    ui.paint(&node, Size::new(160.0, 80.0), &mut canvas);
    assert!(ui.focus_widget(6, false));
    let keyboard = ui.event(Event::Key {
        key: Key::Space,
        modifiers: Modifiers::default(),
    });
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 20.0, 20.0, 20)));
    let pointer = ui.event(Event::Pointer(point(1, PointerPhase::Up, 20.0, 20.0, 30)));
    for response in [keyboard, pointer] {
        assert_eq!(
            response.actions[0].target_bounds,
            Some(Rect::new(12.0, 10.0, 90.0, 30.0)),
        );
    }
}

fn point(id: u32, phase: PointerPhase, x: f32, y: f32, time: u64) -> PointerEvent {
    PointerEvent::new(id, phase, Point::new(x, y), time)
}

#[test]
fn loading_button_drops_a_pending_press_and_honors_reduced_motion() {
    use ffcrate::Button;
    let view = |loading| Node::column().child(Button::new(7, 9, "Install").loading(loading));
    let size = Size::new(160.0, 72.0);
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    ui.paint(&view(false), size, &mut canvas);
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 20.0, 14.0, 1)));
    ui.paint(&view(true), size, &mut canvas);
    let release = ui.event(Event::Pointer(point(1, PointerPhase::Up, 20.0, 14.0, 20)));
    assert!(release.actions.is_empty());
    assert!(ui.event(Event::Tick(1_000)).redraw);
    ui.set_reduced_motion(true);
    ui.paint(&view(true), size, &mut canvas);
    assert!(!ui.event(Event::Tick(1_500)).redraw);
}

#[test]
fn a_diagonal_pointer_path_keeps_the_submenu_open_until_the_choice() {
    let root = Node::column().key(410).context_menu(ContextMenu::new([
        MenuItem::submenu(
            "Export",
            [MenuItem::action("CSV", 602), MenuItem::action("Excel", 603)],
        ),
        MenuItem::action("Refresh", 604),
    ]));
    let size = Size::new(480.0, 260.0);
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    let pointer = |phase, x, y, time| Event::Pointer(point(1, phase, x, y, time));
    ui.paint(&root, size, &mut canvas);
    ui.event(Event::ContextMenu(Point::new(16.0, 16.0)));
    ui.paint(&root, size, &mut canvas);
    ui.event(pointer(PointerPhase::Move, 86.0, 39.0, 40));
    canvas.text.clear();
    ui.paint(&root, size, &mut canvas);
    assert!(!canvas.text.iter().any(|(_, label)| label == "Excel"));
    ui.event(Event::Tick(210));
    ui.paint(&root, size, &mut canvas);
    ui.event(Event::Tick(800));
    ui.event(pointer(PointerPhase::Move, 111.0, 55.0, 810));
    ui.event(Event::Tick(1200));
    ui.event(pointer(PointerPhase::Move, 145.0, 63.0, 1260));
    ui.event(Event::Tick(1700));
    canvas.text.clear();
    ui.paint(&root, size, &mut canvas);
    let excel = canvas
        .text
        .iter()
        .find(|(_, label)| label == "Excel")
        .unwrap()
        .0;
    ui.event(pointer(
        PointerPhase::Move,
        excel.x + 6.0,
        excel.y + 6.0,
        1750,
    ));
    ui.event(pointer(
        PointerPhase::Down,
        excel.x + 6.0,
        excel.y + 6.0,
        1751,
    ));
    let picked = ui.event(pointer(
        PointerPhase::Up,
        excel.x + 6.0,
        excel.y + 6.0,
        1752,
    ));
    let result = &picked.actions[0];
    assert_eq!(
        (result.target, result.id, result.kind),
        (410, 603, ActionKind::MenuSelect)
    );

    ui.event(Event::ContextMenu(Point::new(16.0, 16.0)));
    ui.paint(&root, size, &mut canvas);
    ui.event(pointer(PointerPhase::Move, 86.0, 39.0, 2000));
    ui.event(Event::Tick(2170));
    ui.paint(&root, size, &mut canvas);
    ui.event(pointer(PointerPhase::Move, 147.0, 62.0, 2200));
    ui.event(Event::Tick(2920));
    canvas.text.clear();
    ui.paint(&root, size, &mut canvas);
    assert!(!canvas.text.iter().any(|(_, label)| label == "Excel"));
    assert_eq!(canvas.depth, 0);
}

#[test]
fn a_context_preview_opens_after_its_hold_and_cancels_when_dragged() {
    let root = Node::column().child(
        Node::pressable()
            .key(415)
            .action(610)
            .width(180.0)
            .height(72.0)
            .context_menu(
                ContextMenu::new([MenuItem::action("Archive", 611)])
                    .preview(ffcrate::MenuPreview::default().hold_ms(700)),
            )
            .child(Node::label().text("Hold to preview")),
    );
    let size = Size::new(300.0, 230.0);
    let mut ui = Ui::new();
    let pointer = |phase, x, y, time| Event::Pointer(point(1, phase, x, y, time));
    let menu_visible = |ui: &mut Ui| {
        let mut frame = Recording::default();
        ui.paint(&root, size, &mut frame);
        frame.text.iter().any(|(_, text)| text == "Archive")
    };
    assert!(!menu_visible(&mut ui));
    ui.event(pointer(PointerPhase::Down, 24.0, 24.0, 100));
    ui.event(pointer(PointerPhase::Move, 38.0, 24.0, 120));
    ui.event(Event::Tick(850));
    assert!(!menu_visible(&mut ui));
    ui.event(pointer(PointerPhase::Up, 38.0, 24.0, 860));

    ui.event(pointer(PointerPhase::Down, 24.0, 24.0, 1000));
    ui.event(Event::Tick(1699));
    assert!(!menu_visible(&mut ui));
    assert!(ui.event(Event::Tick(1700)).redraw);
    assert!(menu_visible(&mut ui));

    let released = ui.event(pointer(PointerPhase::Up, 24.0, 24.0, 1710));
    assert!(released.actions.is_empty());
    assert!(menu_visible(&mut ui));
    ui.event(Event::Key {
        key: Key::Escape,
        modifiers: Modifiers::default(),
    });
    assert!(menu_visible(&mut ui));
    assert!(ui.event(Event::Tick(1850)).redraw);
    assert!(!menu_visible(&mut ui));
}

#[test]
fn context_menus_do_not_apply_a_backdrop_by_default() {
    for menu in [
        ContextMenu::new([MenuItem::action("Edit", 500)]),
        ContextMenu::new([MenuItem::action("Edit", 500)]).preview(ffcrate::MenuPreview::default()),
    ] {
        let root = view! { <View context_menu={menu}><Text text="Source"/></View> };
        let mut ui = Ui::new();
        let size = Size::new(280.0, 230.0);
        ui.paint(&root, size, &mut Recording::default());
        ui.event(Event::ContextMenu(Point::new(10.0, 10.0)));
        ui.event(Event::Tick(180));
        let mut canvas = Recording::default();
        ui.paint(&root, size, &mut canvas);
        assert!(canvas.text.iter().any(|(_, label)| label == "Edit"));
        assert!(canvas.blurs.is_empty());
        assert!(
            !canvas
                .fills
                .iter()
                .any(|(rect, _)| rect.width == size.width && rect.height == size.height)
        );
    }
}

#[test]
fn context_menu_animates_the_backdrop_in_both_directions() {
    let menu = ContextMenu::new([MenuItem::action("Edit", 500)])
        .preview(ffcrate::MenuPreview::default().blur(8.0));
    let root = view! { <View context_menu={menu}><Text text="Source"/></View> };
    let mut ui = Ui::new();
    let size = Size::new(280.0, 230.0);
    let frame = |ui: &mut Ui| {
        let mut canvas = Recording::default();
        ui.paint(&root, size, &mut canvas);
        canvas
    };
    frame(&mut ui);
    ui.event(Event::ContextMenu(Point::new(40.0, 40.0)));
    assert!(frame(&mut ui).blurs.is_empty());
    assert!(ui.event(Event::Tick(60)).redraw);
    let (_, growing, alpha) = frame(&mut ui).blurs[0];
    assert!(growing > 0.0 && growing < 8.0 && alpha > 0);
    ui.event(Event::Tick(180));
    assert_eq!(frame(&mut ui).blurs[0].1, 8.0);
    ui.event(Event::Key {
        key: Key::Escape,
        modifiers: Modifiers::default(),
    });
    assert!(ui.event(Event::Tick(250)).redraw);
    let (_, fading, _) = frame(&mut ui).blurs[0];
    assert!(fading > 0.0 && fading < 8.0);
    assert!(ui.event(Event::Tick(320)).redraw);
    assert!(frame(&mut ui).blurs.is_empty());
}

#[test]
fn hero_moves_one_bitmap_between_cover_and_contain_and_reverses_in_place() {
    use ffcrate::{Dialog, GlobalId, Hero};
    let id = GlobalId::new(80_100);
    let hero = Hero::new(id).duration(200).easing(Easing::Linear);
    let build = |open| {
        let mut root = Node::column().child(
            Node::scroll_view()
                .key(80_101)
                .height(105.0)
                .content_padding(ffcrate::Edges::all(12.0))
                .child(Node::column().child(if open {
                    Node::spacer().width(100.0).height(64.0)
                } else {
                    hero.source(
                        Node::picture()
                            .src("test.png")
                            .width(100.0)
                            .height(64.0)
                            .fit(ImageFit::Cover),
                    )
                })),
        );
        if open {
            root = root.child(Dialog::cover(
                GlobalId::new(80_102),
                "Viewer",
                hero.destination(Node::picture().src("test.png").fit(ImageFit::Contain)),
            ));
        }
        root
    };
    let mut ui = Ui::new();
    let size = Size::new(320.0, 240.0);
    let frame = |ui: &mut Ui, open| {
        let mut canvas = Recording {
            picture_size: Some(Size::new(64.0, 64.0)),
            ..Recording::default()
        };
        ui.paint(&build(open), size, &mut canvas);
        assert_eq!(canvas.pictures.len() + canvas.images.len(), 1);
        canvas
    };
    let thumbnail = Rect::new(12.0, 12.0, 100.0, 64.0);
    let full = Rect::new(0.0, 0.0, size.width, size.height);
    let cropped = (
        Rect::new(12.0, -6.0, 100.0, 100.0),
        ImageFit::Stretch,
        ImageCrop::FULL,
    );
    let contained = (
        Rect::new(40.0, 0.0, 240.0, 240.0),
        ImageFit::Stretch,
        ImageCrop::FULL,
    );
    let halfway = (
        Rect::new(26.0, -3.0, 170.0, 170.0),
        ImageFit::Stretch,
        ImageCrop::FULL,
    );
    assert_eq!(frame(&mut ui, false).pictures, [thumbnail]);
    ui.event(Event::Tick(10));
    assert_eq!(frame(&mut ui, true).images, [cropped]);
    assert!(ui.event(Event::Tick(110)).redraw);
    assert_eq!(frame(&mut ui, true).images, [halfway]);
    ui.event(Event::Tick(210));
    assert_eq!(frame(&mut ui, true).pictures, [full]);
    assert_eq!(frame(&mut ui, false).images, [contained]);
    ui.event(Event::Tick(310));
    assert_eq!(frame(&mut ui, false).images, [halfway]);
    ui.event(Event::Tick(410));
    assert_eq!(frame(&mut ui, false).pictures, [thumbnail]);

    assert_eq!(frame(&mut ui, true).images, [cropped]);
    ui.event(Event::Tick(460));
    let interrupted = frame(&mut ui, true).images;
    assert_eq!(frame(&mut ui, false).images, interrupted);
    ui.event(Event::Tick(660));
    assert_eq!(frame(&mut ui, false).pictures, [thumbnail]);
}

#[test]
#[cfg(feature = "webview")]
fn a_remote_view_without_an_embedder_opens_the_system_browser() {
    let url = "https://example.com/lesson";
    let root = Node::web_view(416, ffcrate::webview::WebView::url(url).unwrap())
        .width(220.0)
        .height(120.0);
    let size = Size::new(300.0, 200.0);
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    ui.paint(&root, size, &mut canvas);
    assert!(
        canvas
            .text
            .iter()
            .any(|(_, text)| text == "Open in browser")
    );
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 25.0, 20.0, 10)));
    let released = ui.event(Event::Pointer(point(1, PointerPhase::Up, 25.0, 20.0, 40)));
    assert_eq!(released.open_browser.as_deref(), Some(url));
    assert!(released.actions.is_empty());
    let enter = ui.event(Event::Key {
        key: Key::Enter,
        modifiers: Modifiers::default(),
    });
    assert_eq!(enter.open_browser.as_deref(), Some(url));

    let root = root.child(Node::label().text("Application fallback"));
    let mut canvas = Recording::default();
    ui.paint(&root, size, &mut canvas);
    assert!(
        canvas
            .text
            .iter()
            .any(|(_, text)| text == "Application fallback")
    );
    assert!(
        !canvas
            .text
            .iter()
            .any(|(_, text)| text == "Open in browser")
    );
}

#[test]
fn a_context_preview_keeps_the_source_width_and_scrolls_the_original_height() {
    let root = Node::column().child(
        Node::column()
            .key(415)
            .width(210.0)
            .height(455.0)
            .context_menu(
                ContextMenu::new([MenuItem::action("Archive", 611)]).preview(
                    ffcrate::MenuPreview::default()
                        .reactions([ffcrate::MenuReaction::new("👍", "Approve", 612)]),
                ),
            )
            .child(Node::label().text("Preview start"))
            .child(Node::label().text("Preview end").height(420.0)),
    );
    let size = Size::new(310.0, 260.0);
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    ui.paint(&root, size, &mut canvas);
    let at = Point::new(20.0, 20.0);
    ui.event(Event::ContextMenu(at));
    canvas.text.clear();
    ui.paint(&root, size, &mut canvas);
    assert_eq!(
        canvas
            .text
            .iter()
            .filter(|(_, text)| text == "Preview start")
            .count(),
        1
    );
    assert!(
        canvas
            .fills
            .iter()
            .any(|(rect, _)| rect.width == 210.0 && rect.height < 260.0)
    );
    let pointer = Point::new(24.0, 105.0);
    assert!(
        ui.event(Event::Wheel {
            position: pointer,
            dx: 0.0,
            dy: 86.0
        })
        .redraw
    );
    let emoji = canvas.text.iter().find(|(_, text)| text == "👍").unwrap().0;
    ui.event(Event::Pointer(point(
        1,
        PointerPhase::Down,
        emoji.x + 3.0,
        emoji.y + 3.0,
        80,
    )));
    let selected = ui.event(Event::Pointer(point(
        1,
        PointerPhase::Up,
        emoji.x + 3.0,
        emoji.y + 3.0,
        110,
    )));
    assert_eq!(selected.actions[0].kind, ActionKind::MenuSelect);
    assert_eq!(selected.actions[0].id, 612);
    assert_eq!(selected.actions[0].value, "👍");
}

#[test]
fn a_left_opening_submenu_tracks_direction_and_releases_on_reversal() {
    let root = Node::column().context_menu(ContextMenu::new([
        MenuItem::submenu("Export", [MenuItem::action("Excel", 603)]),
        MenuItem::action("Refresh", 604),
    ]));
    let size = Size::new(490.0, 260.0);
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    let moved = |x, y, time| Event::Pointer(point(1, PointerPhase::Move, x, y, time));
    ui.paint(&root, size, &mut canvas);
    ui.event(Event::ContextMenu(Point::new(300.0, 16.0)));
    ui.paint(&root, size, &mut canvas);
    ui.event(moved(396.0, 40.0, 30));
    ui.event(Event::Tick(200));
    ui.paint(&root, size, &mut canvas);
    ui.event(moved(345.0, 55.0, 500));
    ui.event(Event::Tick(850));
    canvas.text.clear();
    ui.paint(&root, size, &mut canvas);
    assert!(
        canvas
            .text
            .iter()
            .any(|(at, label)| at.x < 300.0 && label == "Excel")
    );
    ui.event(moved(398.0, 66.0, 900));
    ui.event(Event::Tick(1120));
    canvas.text.clear();
    ui.paint(&root, size, &mut canvas);
    assert!(!canvas.text.iter().any(|(_, label)| label == "Excel"));
}

#[test]
fn press_ripple_expands_from_the_pointer_and_finishes() {
    let root = Node::pressable()
        .action(19)
        .height(40.0)
        .width(100.0)
        .radius(9.0)
        .ripple(Color::rgba(50, 110, 210, 80));
    let size = Size::new(120.0, 90.0);
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    ui.paint(&root, size, &mut canvas);
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 18.0, 22.0, 30)));
    ui.paint(&root, size, &mut canvas);
    let (first, color) = canvas.waves.pop().unwrap();
    assert_eq!(
        (first.x + first.width / 2.0, first.y + first.height / 2.0),
        (18.0, 22.0)
    );
    let released = ui.event(Event::Pointer(point(1, PointerPhase::Up, 18.0, 22.0, 80)));
    assert_eq!(released.actions[0].id, 19);
    ui.event(Event::Tick(180));
    ui.paint(&root, size, &mut canvas);
    let (expanded, faded) = canvas.waves.pop().unwrap();
    assert!(expanded.width > first.width && faded.a < color.a);
    ui.event(Event::Tick(500));
    ui.paint(&root, size, &mut canvas);
    assert!(canvas.waves.is_empty());
    assert_eq!(canvas.depth, 0);
}

#[test]
fn title_bar_controls_and_drag_region_do_not_overlap() {
    let root = Node::column().child(Node::title_bar());
    let mut ui = Ui::new();
    ui.paint(&root, Size::new(300.0, 60.0), &mut Recording::default());
    assert!(ui.is_window_drag_region(Point::new(130.0, 22.0)));
    for (x, expected) in [
        (23.0, WindowControl::Close),
        (46.0, WindowControl::Minimize),
        (69.0, WindowControl::ToggleMaximized),
    ] {
        assert!(!ui.is_window_drag_region(Point::new(x, 22.0)));
        ui.event(Event::Pointer(point(1, PointerPhase::Down, x, 22.0, 30)));
        let released = ui.event(Event::Pointer(point(1, PointerPhase::Up, x, 22.0, 90)));
        assert_eq!(released.window_control, Some(expected));
    }
}

#[test]
fn windows_caption_controls_share_a_row_with_interactive_content() {
    let content = Node::row().align(Align::Center).child(
        Node::pressable()
            .action(604)
            .key(604)
            .width(100.0)
            .height(32.0),
    );
    for (width, placement, paths) in [
        (360.0, WindowPlacement::Restored, 4),
        (840.0, WindowPlacement::Maximized, 5),
    ] {
        let root = Node::column().child(Node::windows_title_bar_with_placement(
            content.clone(),
            placement,
        ));
        let mut ui = Ui::new();
        let mut canvas = Recording::default();
        ui.paint(&root, Size::new(width, 60.0), &mut canvas);
        assert_eq!(canvas.strokes.len(), paths);
        assert!(
            canvas.strokes.iter().flatten().all(|point| {
                point.x >= width - Node::WINDOWS_CAPTION_WIDTH && point.x <= width
            })
        );
        assert!(ui.is_window_drag_region(Point::new(130.0, 21.0)));
        assert!(!ui.is_window_drag_region(Point::new(30.0, 21.0)));
        ui.event(Event::Pointer(point(1, PointerPhase::Down, 30.0, 21.0, 10)));
        let released = ui.event(Event::Pointer(point(1, PointerPhase::Up, 30.0, 21.0, 30)));
        assert_eq!(released.actions[0].id, 604);
        for (index, expected) in [
            WindowControl::Close,
            WindowControl::ToggleMaximized,
            WindowControl::Minimize,
        ]
        .into_iter()
        .enumerate()
        {
            let x = width - 23.0 - index as f32 * 46.0;
            assert_eq!(ui.window_control_at(Point::new(x, 21.0)), Some(expected));
            assert!(!ui.is_window_drag_region(Point::new(x, 21.0)));
            ui.event(Event::Pointer(point(1, PointerPhase::Down, x, 21.0, 50)));
            let released = ui.event(Event::Pointer(point(1, PointerPhase::Up, x, 21.0, 80)));
            assert_eq!(released.window_control, Some(expected));
        }
    }

    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    let root = Node::column().child(Node::windows_title_bar_with_placement(
        content,
        WindowPlacement::Fullscreen,
    ));
    ui.paint(&root, Size::new(840.0, 60.0), &mut canvas);
    assert!(canvas.strokes.is_empty());
    assert_eq!(ui.window_control_at(Point::new(817.0, 21.0)), None);
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 30.0, 21.0, 10)));
    let released = ui.event(Event::Pointer(point(1, PointerPhase::Up, 30.0, 21.0, 30)));
    assert_eq!(released.actions[0].id, 604);
}

fn sortable_list(group: ffcrate::dnd::Sortable, count: u64) -> Node {
    group.container(Node::column().gap(8.0).children((1..=count).map(|id| {
        group.item(
            id,
            Node::row()
                .height(36.0)
                .align(Align::Center)
                .child(group.handle(id, 100 + id, "Drag").width(30.0).height(32.0))
                .child(
                    Node::pressable()
                        .key(200 + id)
                        .action(300 + id)
                        .width(44.0)
                        .height(32.0)
                        .text("Edit"),
                )
                .child(Node::label().text(format!("Card {id}"))),
        )
    })))
}

#[test]
fn kanban_moves_a_placeholder_to_an_empty_column_then_lands_the_card() {
    use ffcrate::dnd::{ItemPlacement, Mode, Sortable, Transfer};

    let make = |moved| {
        Node::row().gap(10.0).children((0..3).map(|column| {
            let group = Sortable::new(70_001 + column, 70_010, Mode::Move).board(70_000);
            let mut body = Node::column().width(100.0).height(160.0).gap(6.0);
            if column == 1 {
                body = body.child(group.item(103, Node::label().text("Waiting").height(30.0)));
            }
            if if moved { column == 2 } else { column == 0 } {
                body = body.child(group.item_with(101, |placement| {
                    Some(match placement {
                        ItemPlacement::Inline => Node::row()
                            .height(30.0)
                            .child(group.handle(101, 201, "Move card").width(28.0))
                            .child(Node::label().text("Card")),
                        ItemPlacement::Placeholder => Node::label().text("Empty slot"),
                        ItemPlacement::Overlay => Node::label().text("Dragging card"),
                    })
                }));
            }
            group.container(body)
        }))
    };
    let mut ui = Ui::new();
    let draw = |ui: &mut Ui, moved| {
        let mut canvas = Recording::default();
        ui.paint(&make(moved), Size::new(320.0, 170.0), &mut canvas);
        canvas.text
    };
    draw(&mut ui, false);
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 14.0, 14.0, 10)));
    let hover = ui.event(Event::Pointer(point(
        1,
        PointerPhase::Move,
        260.0,
        80.0,
        30,
    )));
    assert!(hover.actions.is_empty());
    draw(&mut ui, false);
    assert!(ui.event(Event::Tick(220)).redraw);
    let shifted = draw(&mut ui, false);
    assert!(
        shifted
            .iter()
            .any(|(p, label)| p.x >= 220.0 && label == "Empty slot")
    );
    assert!(shifted.iter().all(|(_, label)| label != "Card"));
    let release = ui.event(Event::Pointer(point(1, PointerPhase::Up, 260.0, 80.0, 230)));
    assert_eq!(release.actions.len(), 1);
    assert_eq!(
        release.actions[0].transfer(),
        Some(Transfer::new(70_001, 101, 70_003, None))
    );
    assert!(
        draw(&mut ui, true)
            .iter()
            .any(|(_, label)| label == "Dragging card")
    );
    assert!(ui.event(Event::Tick(470)).redraw);
    let landed = draw(&mut ui, true);
    assert!(
        landed
            .iter()
            .any(|(p, label)| p.x >= 220.0 && label == "Card")
    );
    assert!(landed.iter().all(|(_, label)| label != "Dragging card"));
}

#[test]
fn kanban_insertion_marker_does_not_move_destination_rows_before_drop() {
    use ffcrate::dnd::{Mode, Sortable, Transfer};

    let source = Sortable::new(7401, 7410, Mode::Move)
        .board(7400)
        .insertion_indicator();
    let target = Sortable::new(7402, 7410, Mode::Move)
        .board(7400)
        .insertion_indicator();
    let handle = source
        .handle(7421, 7422, "Move card")
        .width(28.0)
        .height(30.0);
    let card = source.item(
        7421,
        view! { <Row class="h-8">{handle}<Text text="Source"/></Row> },
    );
    let waiting = target.item(7423, view! { <Text class="h-8" text="Destination"/> });
    let source = source.container(view! { <View width={100.0} height={180.0}>{card}</View> });
    let target = target.container(view! { <View width={100.0} height={180.0}>{waiting}</View> });
    let root = view! { <Row class="gap-2">{source}{target}</Row> };
    let mut ui = Ui::new();
    let draw = |ui: &mut Ui| {
        let mut canvas = Recording::default();
        ui.paint(&root, Size::new(230.0, 180.0), &mut canvas);
        canvas
    };
    let destination = |canvas: &Recording| {
        canvas
            .text
            .iter()
            .find(|(_, label)| label == "Destination")
            .unwrap()
            .0
    };
    let initial = destination(&draw(&mut ui));
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 14.0, 14.0, 10)));
    let hover = ui.event(Event::Pointer(point(1, PointerPhase::Move, 134.0, 5.0, 30)));
    assert!(hover.actions.is_empty());
    let during_drag = draw(&mut ui);
    assert_eq!(destination(&during_drag), initial);
    assert!(
        during_drag
            .fills
            .iter()
            .any(|(rect, _)| rect.x >= 100.0 && rect.height == 2.0)
    );
    let released = ui.event(Event::Pointer(point(1, PointerPhase::Up, 134.0, 5.0, 50)));
    assert_eq!(released.actions.len(), 1);
    assert_eq!(
        released.actions[0].transfer(),
        Some(Transfer::new(7401, 7421, 7402, Some(7423)))
    );
}

#[test]
fn sortable_projects_the_placeholder_and_lands_in_the_committed_slot() {
    use ffcrate::{
        Pose,
        dnd::{DropAnimation, ItemPlacement, Mode, PickupAnimation, Sortable},
    };

    let group = Sortable::new(900, 901, Mode::Move)
        .pickup_animation(PickupAnimation::custom(Pose::IDENTITY, 0, Easing::Linear))
        .drop_animation(DropAnimation::custom(200, Easing::Linear, 0.0))
        .reflow(160, Easing::Linear);
    let build = |ids: [u64; 3]| {
        group.container(Node::column().gap(8.0).children(ids.map(|id| {
            group.item_with(id, |placement| {
                Some(match placement {
                    ItemPlacement::Inline => Node::row()
                        .height([44.0, 34.0, 38.0][id as usize - 1])
                        .child(group.handle(id, id + 100, "Drag card").width(30.0))
                        .child(Node::label().text(format!("Inline {id}"))),
                    ItemPlacement::Placeholder => Node::label().text(format!("Gap {id}")),
                    ItemPlacement::Overlay => Node::label().text(format!("Preview {id}")),
                })
            })
        })))
    };
    let mut order = [1, 2, 3];
    let root = build(order);
    let mut ui = Ui::new();
    let size = Size::new(270.0, 168.0);
    let frame = |ui: &mut Ui, root: &Node| {
        let mut frame = Recording::default();
        ui.paint(root, size, &mut frame);
        frame.text
    };
    let position = |texts: &[(Point, String)], label: &str| {
        texts
            .iter()
            .find(|(_, text)| text == label)
            .map(|(point, _)| *point)
    };
    let at_rest = frame(&mut ui, &root);
    let original_second = position(&at_rest, "Inline 2").unwrap();
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 15.0, 18.0, 10)));
    ui.event(Event::Pointer(point(
        1,
        PointerPhase::Move,
        130.0,
        111.0,
        20,
    )));
    let picked_up = frame(&mut ui, &root);
    assert!(position(&picked_up, "Inline 1").is_none());
    assert!(position(&picked_up, "Preview 1").is_some());
    assert!(position(&picked_up, "Gap 1").is_some());
    ui.event(Event::Tick(100));
    let shifting = frame(&mut ui, &root);
    let moving_second = position(&shifting, "Inline 2").unwrap();
    assert!(moving_second.y > 0.0 && moving_second.y < original_second.y);
    ui.event(Event::Tick(190));
    let shifted = frame(&mut ui, &root);
    let gap = position(&shifted, "Gap 1").unwrap();
    assert_eq!(gap.y, 88.0);

    let dropped = ui.event(Event::Pointer(point(
        1,
        PointerPhase::Up,
        130.0,
        111.0,
        200,
    )));
    assert_eq!(dropped.actions.len(), 1);
    dropped.actions[0]
        .reorder()
        .unwrap()
        .apply(&mut order, |id| *id)
        .unwrap();
    assert_eq!(order, [2, 3, 1]);
    let committed = build(order);
    let releasing = frame(&mut ui, &committed);
    let before = position(&releasing, "Preview 1").unwrap();
    assert_eq!(position(&releasing, "Gap 1"), Some(gap));
    ui.event(Event::Tick(300));
    let in_flight = position(&frame(&mut ui, &committed), "Preview 1").unwrap();
    assert!(in_flight.x > gap.x && in_flight.x < before.x);
    assert!(ui.event(Event::Tick(400)).redraw);
    let inline = frame(&mut ui, &committed);
    assert!(position(&inline, "Gap 1").is_none());
    assert!(position(&inline, "Preview 1").is_none());
    assert_eq!(position(&inline, "Inline 1").unwrap().y, gap.y);
    assert_eq!(ui.focused(), Some(101));
}

#[test]
fn sortable_pointer_drop_commits_once_and_keeps_nested_controls_interactive() {
    use ffcrate::dnd::{Mode, Reorder, Sortable};

    for (mode, expected) in [(Mode::Swap, [4, 2, 3, 1]), (Mode::Move, [2, 3, 4, 1])] {
        let group = Sortable::new(900, 901, mode);
        let root = sortable_list(group, 4);
        let mut ui = Ui::new();
        let size = Size::new(240.0, 180.0);
        ui.paint(&root, size, &mut Recording::default());
        ui.event(Event::Pointer(point(1, PointerPhase::Down, 48.0, 18.0, 10)));
        let edit = ui.event(Event::Pointer(point(1, PointerPhase::Up, 48.0, 18.0, 20)));
        assert_eq!(edit.actions[0].id, 301);
        ui.event(Event::Pointer(point(1, PointerPhase::Down, 16.0, 18.0, 30)));
        let moved = ui.event(Event::Pointer(point(
            1,
            PointerPhase::Move,
            150.0,
            148.0,
            60,
        )));
        assert!(moved.actions.is_empty());
        assert_eq!(
            ui.cursor_at(Point::new(150.0, 148.0)),
            ffcrate::Cursor::Grabbing
        );
        ui.paint(&root, size, &mut Recording::default());
        let dropped = ui.event(Event::Pointer(point(1, PointerPhase::Up, 150.0, 148.0, 80)));
        assert_eq!(dropped.actions.len(), 1);
        let action = &dropped.actions[0];
        assert_eq!((action.target, action.id), (900, 901));
        assert_eq!(action.reorder(), Some(Reorder::new(1, 4, mode)));
        let mut items = [1, 2, 3, 4];
        action
            .reorder()
            .unwrap()
            .apply(&mut items, |id| *id)
            .unwrap();
        assert_eq!(items, expected);
        let later = ui.event(Event::Pointer(point(
            1,
            PointerPhase::Up,
            150.0,
            148.0,
            100,
        )));
        assert!(later.actions.is_empty());
    }
}

#[test]
fn sortable_autoscrolls_and_keyboard_reorders_past_the_initial_viewport() {
    use ffcrate::dnd::{Mode, Reorder, Sortable};

    let root = Node::scroll_view()
        .key(950)
        .child(sortable_list(Sortable::new(900, 901, Mode::Move), 12));
    let mut ui = Ui::new();
    let size = Size::new(240.0, 130.0);
    ui.paint(&root, size, &mut Recording::default());
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 16.0, 18.0, 10)));
    ui.event(Event::Pointer(point(
        1,
        PointerPhase::Move,
        130.0,
        125.0,
        30,
    )));
    for time in (46..=510).step_by(16) {
        ui.event(Event::Tick(time));
        ui.paint(&root, size, &mut Recording::default());
    }
    let dropped = ui.event(Event::Pointer(point(
        1,
        PointerPhase::Up,
        130.0,
        125.0,
        530,
    )));
    let drop = dropped.actions[0].reorder().unwrap();
    assert_eq!((drop.source, drop.mode), (1, Mode::Move));
    assert!(drop.target > 3);

    let mut ui = Ui::new();
    ui.paint(&root, size, &mut Recording::default());
    assert!(ui.focus_widget(101, false));
    let key = |key| Event::Key {
        key,
        modifiers: Modifiers::default(),
    };
    ui.event(key(Key::Space));
    for _ in 0..6 {
        ui.event(key(Key::Down));
        ui.paint(&root, size, &mut Recording::default());
    }
    let drop = ui.event(key(Key::Enter));
    assert_eq!(
        drop.actions[0].reorder(),
        Some(Reorder::new(1, 7, Mode::Move))
    );
    assert_eq!(ui.focused(), Some(101));
}

#[test]
fn sortable_cancels_on_escape_or_release_outside_the_collection() {
    use ffcrate::dnd::{Mode, Sortable};
    let node = sortable_list(Sortable::new(900, 901, Mode::Swap), 4);
    let mut ui = Ui::new();
    ui.paint(&node, Size::new(240.0, 180.0), &mut Recording::default());
    for escape in [false, true] {
        ui.event(Event::Pointer(point(1, PointerPhase::Down, 16.0, 18.0, 10)));
        ui.event(Event::Pointer(point(
            1,
            PointerPhase::Move,
            130.0,
            60.0,
            30,
        )));
        let x = if escape {
            let cancel = ui.event(Event::Key {
                key: Key::Escape,
                modifiers: Modifiers::default(),
            });
            assert!(cancel.actions.is_empty());
            130.0
        } else {
            290.0
        };
        let dropped = ui.event(Event::Pointer(point(1, PointerPhase::Up, x, 60.0, 60)));
        assert!(dropped.actions.is_empty());
    }
}

#[test]
fn pan_wins_over_tap_and_long_press_wins_over_tap() {
    let mut detector = GestureDetector::new(Gesture::TAP | Gesture::PAN | Gesture::LONG_PRESS)
        .long_press_after(20);
    detector.pointer(point(1, PointerPhase::Down, 0.0, 0.0, 0), true);
    let event = detector.pointer(point(1, PointerPhase::Move, 12.0, 0.0, 10), true);
    assert_eq!(
        (event[0].gesture, event[0].phase),
        (Gesture::PAN, GesturePhase::Began)
    );
    assert!(detector.tick(30, true).is_none());
    let end = detector.pointer(point(1, PointerPhase::Up, 12.0, 0.0, 36), true);
    assert_eq!(
        (end[0].gesture, end[0].phase),
        (Gesture::PAN, GesturePhase::Ended)
    );

    detector.pointer(point(1, PointerPhase::Down, 0.0, 0.0, 40), true);
    assert_eq!(
        detector.tick(64, true).unwrap().gesture,
        Gesture::LONG_PRESS
    );
    let end = detector.pointer(point(1, PointerPhase::Up, 0.0, 0.0, 65), true);
    assert_eq!(end[0].gesture, Gesture::LONG_PRESS);
}

#[test]
fn pinch_tracks_two_contacts_and_cancels_the_pan() {
    let mut detector = GestureDetector::new(Gesture::PINCH | Gesture::PAN);
    detector.pointer(point(1, PointerPhase::Down, 0.0, 0.0, 0), true);
    detector.pointer(point(1, PointerPhase::Move, 10.0, 0.0, 1), true);
    let events = detector.pointer(point(2, PointerPhase::Down, 30.0, 0.0, 2), true);
    assert_eq!(
        (events[0].gesture, events[0].phase),
        (Gesture::PAN, GesturePhase::Cancelled)
    );
    assert_eq!(
        (events[1].gesture, events[1].phase),
        (Gesture::PINCH, GesturePhase::Began)
    );
    let events = detector.pointer(point(2, PointerPhase::Move, 50.0, 0.0, 3), true);
    assert!((events[0].scale - 2.0).abs() < 0.01);
}

#[test]
fn a_scrolling_parent_claims_a_drag_before_the_child_can_press() {
    let root = Node::scroll_view()
        .key(1)
        .height(100.0)
        .child(
            Node::pressable()
                .key(2)
                .action(42)
                .height(42.0)
                .child("Press"),
        )
        .child(Node::spacer().height(300.0))
        .child("Tail");
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    ui.paint(&root, Size::new(200.0, 100.0), &mut canvas);
    let first_y = canvas.text[0].0.y;
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 20.0, 30.0, 0)));
    ui.event(Event::Pointer(point(1, PointerPhase::Move, 20.0, 10.0, 30)));
    let release = ui.event(Event::Pointer(point(1, PointerPhase::Up, 20.0, 10.0, 31)));
    assert!(release.actions.is_empty());

    canvas.text.clear();
    ui.paint(&root, Size::new(200.0, 100.0), &mut canvas);
    assert_eq!(canvas.text[0].0.y, first_y - 20.0);
}

#[test]
fn tall_sidebar_releases_on_reversal_and_moves_its_hit_targets() {
    use ffcrate::StickySidebar;

    let color = Color::rgba(73, 132, 205, 255);
    let panel = Node::column()
        .height(160.0)
        .background(color)
        .child(Node::spacer().height(132.0))
        .child(
            Node::pressable()
                .key(12)
                .action(42)
                .height(28.0)
                .child("Filter"),
        );
    let root = Node::column().child(Node::spacer().height(20.0)).child(
        Node::scroll_view()
            .key(10)
            .height(100.0)
            .child(Node::spacer().height(30.0))
            .child(
                Node::row()
                    .child(Node::from(StickySidebar::new(11, panel).spacing(5.0, 7.0)).width(80.0))
                    .child(Node::spacer().height(420.0).flex(1.0)),
            )
            .child(Node::spacer().height(145.0)),
    );
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    let mut scroll_to = |ui: &mut Ui, dy| {
        if dy != 0.0 {
            ui.event(Event::Wheel {
                position: Point::new(160.0, 90.0),
                dx: 0.0,
                dy,
            });
        }
        canvas.fills.clear();
        ui.paint(&root, Size::new(210.0, 135.0), &mut canvas);
        canvas
            .fills
            .iter()
            .find(|(_, ink)| *ink == color)
            .unwrap()
            .0
    };

    assert_eq!(scroll_to(&mut ui, 0.0).y, 50.0);
    let bottom = scroll_to(&mut ui, 130.0);
    assert_eq!(bottom.y + bottom.height, 113.0);
    ui.event(Event::Pointer(point(
        1,
        PointerPhase::Down,
        35.0,
        100.0,
        10,
    )));
    let release = ui.event(Event::Pointer(point(1, PointerPhase::Up, 35.0, 100.0, 11)));
    assert!(release.actions.iter().any(|action| action.id == 42));

    assert_eq!(scroll_to(&mut ui, -20.0).y, bottom.y + 20.0);
    assert_eq!(scroll_to(&mut ui, -60.0).y, 25.0);
    assert_eq!(scroll_to(&mut ui, -10.0).y, 25.0);
    let end = scroll_to(&mut ui, 360.0);
    assert_eq!(end.y + end.height, 70.0);
}

#[test]
fn flash_list_only_lays_out_nearby_rows_and_maps_clicks_to_the_new_offset() {
    let root = Node::flash_list()
        .key(7)
        .action(9)
        .numbered(12_000, "Order")
        .row_height(20.0)
        .overscan(2);
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    let size = Size::new(320.0, 100.0);
    ui.paint(&root, size, &mut canvas);
    assert_eq!(ui.layout_rows(), 7);
    assert_eq!(canvas.depth, 0);
    ui.event(Event::Wheel {
        position: Point::new(10.0, 10.0),
        dx: 0.0,
        dy: 1000.0,
    });
    ui.paint(&root, size, &mut canvas);
    assert_eq!(ui.layout_rows(), 9);
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 12.0, 8.0, 0)));
    let result = ui.event(Event::Pointer(point(1, PointerPhase::Up, 12.0, 8.0, 1)));
    assert_eq!(
        (result.actions[0].kind, result.actions[0].item),
        (ActionKind::ItemPress, Some(51))
    );
}

#[test]
fn jsx_tree_rebuild_preserves_the_focused_unicode_edit() {
    let first = view! { <Column><Input key={76} action={8} /></Column> };
    let changed = view! { <Column gap={5.0}><Text text={"Updated UI"} /><Input key={76} action={8} /></Column> };
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    let size = Size::new(250.0, 150.0);
    ui.paint(&first, size, &mut canvas);
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 12.0, 8.0, 0)));
    ui.event(Event::Pointer(point(1, PointerPhase::Up, 12.0, 8.0, 1)));
    ui.event(Event::Text("Смена".to_owned()));
    ui.paint(&changed, size, &mut canvas);
    assert_eq!(ui.focused(), Some(76));
    let result = ui.event(Event::Key {
        key: Key::Backspace,
        modifiers: Modifiers::default(),
    });
    assert_eq!(result.actions[0].value, "Смен");
}

#[test]
fn grid_uses_fixed_then_fractional_tracks() {
    let grid = Node::grid()
        .gap(10.0)
        .columns([Track::Pixels(40.0), Track::Fr(1.0), Track::Fr(2.0)])
        .children([
            Node::label().text("A"),
            Node::label().text("B"),
            Node::label().text("C"),
        ]);
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    ui.paint(&grid, Size::new(210.0, 100.0), &mut canvas);
    assert_eq!(
        canvas
            .text
            .iter()
            .map(|(point, _)| point.x)
            .collect::<Vec<_>>(),
        vec![0.0, 50.0, 110.0]
    );
}

#[test]
fn rich_clipboard_preserves_inline_content_in_single_and_multiline_fields() {
    let style = TextStyle {
        color: Some(Color::hex(0x33cc99)),
        bold: Some(true),
        ..Default::default()
    };
    let picture = InlineImage::new("test.png", Size::new(38.0, 30.0)).alt("sample");
    let doc = RichDocument::new()
        .span("Смена\n", style)
        .image(picture.clone())
        .text(" ok");
    let root = Node::column().children([
        Node::input()
            .key(100)
            .action(500)
            .height(48.0)
            .document(RichDocument::new()),
        Node::text_area()
            .key(101)
            .action(501)
            .height(112.0)
            .document(doc.clone()),
    ]);
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    ui.paint(&root, Size::new(260.0, 160.0), &mut canvas);
    ui.edit_rich(101, RichCommand::SelectAll);
    let copy = ui.event(Event::Key {
        key: Key::C,
        modifiers: Modifiers {
            shortcut: true,
            shift: false,
        },
    });
    assert_eq!(copy.clipboard.as_deref(), Some("Смена\nsample ok"));
    assert_eq!(copy.rich_clipboard.as_ref(), Some(&doc));

    ui.edit_rich(100, RichCommand::SelectAll);
    let paste = ui.event(Event::Paste(copy.rich_clipboard.unwrap()));
    assert_eq!(paste.actions[0].kind, ActionKind::Change);
    assert_eq!(paste.actions[0].value, "Смена sample ok");
    let pasted = ui.document(100).unwrap();
    assert_eq!(pasted.logical_text(), "Смена \u{fffc} ok");
    assert_eq!(pasted.items()[1], Inline::Image(picture));
    assert_eq!(
        pasted.items()[0],
        Inline::Text {
            text: "Смена ".into(),
            style
        }
    );
    let submitted = ui.event(Event::Key {
        key: Key::Enter,
        modifiers: Modifiers::default(),
    });
    assert_eq!(submitted.actions[0].kind, ActionKind::Submit);

    ui.edit_rich(101, RichCommand::SelectAll);
    ui.event(Event::Text("A\r\nB".into()));
    ui.event(Event::Key {
        key: Key::Enter,
        modifiers: Modifiers::default(),
    });
    assert_eq!(ui.document(101).unwrap().plain_text(), "A\nB\n");
}

#[test]
fn image_commands_keep_the_attachment_selected_and_undo_the_crop() {
    let root = Node::input().key(12).action(13).document(
        RichDocument::new()
            .text("A ")
            .image(InlineImage::new("test.png", Size::new(44.0, 32.0)))
            .text(" B"),
    );
    let size = Size::new(260.0, 64.0);
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    ui.paint(&root, size, &mut canvas);
    let rect = canvas.images[0].0;
    let click = ui.event(Event::Pointer(point(
        1,
        PointerPhase::Down,
        rect.x + 4.0,
        rect.y + 4.0,
        1,
    )));
    let selected = click.actions[0].rich.as_ref().unwrap();
    assert_eq!(selected.selection(), 2..5);
    assert_eq!(selected.image().unwrap().crop, ImageCrop::FULL);

    let crop = ImageCrop::new(0.08, 0.14, 0.56, 0.68);
    ui.edit_rich(12, RichCommand::ImageSize(Size::new(63.0, 38.0)));
    ui.edit_rich(12, RichCommand::ImageFit(ImageFit::Cover));
    ui.edit_rich(12, RichCommand::ImageCrop(crop));
    canvas.images.clear();
    ui.paint(&root, size, &mut canvas);
    let (rect, fit, drawn_crop) = canvas.images[0];
    assert_eq!(
        (rect.width, rect.height, fit, drawn_crop),
        (63.0, 38.0, ImageFit::Cover, crop)
    );
    let undone = ui.edit_rich(12, RichCommand::Undo);
    let change = undone.actions[0].rich.as_ref().unwrap();
    assert_eq!(change.selection(), 2..5);
    assert_eq!(change.image().unwrap().crop, ImageCrop::FULL);
    let redone = ui.edit_rich(12, RichCommand::Redo);
    assert_eq!(
        redone.actions[0]
            .rich
            .as_ref()
            .unwrap()
            .image()
            .unwrap()
            .crop,
        crop
    );
}

#[test]
fn inline_widgets_can_dispatch_actions_and_formatting_uses_the_selected_run() {
    let widget = Node::pressable().action(77).child("Chip");
    let doc = RichDocument::new()
        .text("A")
        .span(
            "B",
            TextStyle {
                bold: Some(true),
                ..Default::default()
            },
        )
        .widget(widget, Size::new(48.0, 25.0), "Chip");
    let root = Node::text_area().key(456).action(78).document(doc);
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    ui.paint(&root, Size::new(210.0, 55.0), &mut canvas);
    let chip = canvas
        .text
        .iter()
        .find(|(_, text)| text == "Chip")
        .unwrap()
        .0;
    ui.event(Event::Pointer(point(
        1,
        PointerPhase::Down,
        chip.x + 2.0,
        chip.y + 2.0,
        1,
    )));
    let result = ui.event(Event::Pointer(point(
        1,
        PointerPhase::Up,
        chip.x + 2.0,
        chip.y + 2.0,
        2,
    )));
    assert_eq!(
        (result.actions[0].id, result.actions[0].kind),
        (77, ActionKind::Press)
    );

    ui.edit_rich(456, RichCommand::SelectAll);
    let key = |key, shift| Event::Key {
        key,
        modifiers: Modifiers {
            shift,
            shortcut: false,
        },
    };
    ui.event(key(Key::Left, false));
    ui.event(key(Key::Right, false));
    ui.event(key(Key::Right, true));
    let changed = ui.edit_rich(456, RichCommand::ToggleBold);
    assert_eq!(
        changed.actions[0].rich.as_ref().unwrap().style.bold,
        Some(false)
    );
    ui.edit_rich(456, RichCommand::ClearFormatting);
    assert!(
        matches!(ui.document(456).unwrap().items(), [Inline::Text { text, style }, Inline::Widget { .. }]
        if text == "AB" && *style == TextStyle::default())
    );
}

#[test]
fn layout_transition_reverses_from_the_current_width() {
    let tree = |width| {
        Node::row().child(
            Node::column()
                .key(99)
                .width(width)
                .background(Color::BLACK)
                .transition(Transition::new(Animate::Width, 200).easing(Easing::Linear)),
        )
    };
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    let size = Size::new(240.0, 96.0);
    let width = |canvas: &Recording| canvas.fills.last().map_or(0.0, |(rect, _)| rect.width);
    ui.paint(&tree(216.0), size, &mut canvas);
    assert_eq!(width(&canvas), 216.0);
    ui.event(Event::Tick(10));
    ui.paint(&tree(0.0), size, &mut canvas);
    assert_eq!(width(&canvas), 216.0);
    assert!(ui.event(Event::Tick(110)).redraw);
    ui.paint(&tree(0.0), size, &mut canvas);
    assert_eq!(width(&canvas), 108.0);
    ui.paint(&tree(216.0), size, &mut canvas);
    assert_eq!(width(&canvas), 108.0);
    ui.event(Event::Tick(210));
    ui.paint(&tree(216.0), size, &mut canvas);
    assert_eq!(width(&canvas), 162.0);
    ui.set_reduced_motion(true);
    canvas.fills.clear();
    ui.paint(&tree(0.0), size, &mut canvas);
    assert_eq!(width(&canvas), 0.0);
}

#[test]
fn collapsible_sidebar_clips_without_reflowing_its_contents() {
    let tree = |open| {
        Node::row()
            .child(
                ffcrate::CollapsibleSidebar::new(
                    1001,
                    160.0,
                    Node::column()
                        .background(Color::BLACK)
                        .child(Node::pressable().key(1002).action(1003).child("Navigation")),
                )
                .open(open),
            )
            .child(Node::label().text("Content").flex(1.0))
    };
    let mut ui = Ui::new();
    let size = Size::new(400.0, 120.0);
    ui.paint(&tree(true), size, &mut Recording::default());
    assert!(ui.focus_widget(1002, false));
    let closed = tree(false);
    ui.paint(&closed, size, &mut Recording::default());
    ui.event(Event::Tick(100));
    let mut frame = Recording::default();
    ui.paint(&closed, size, &mut frame);
    let content_x = frame
        .text
        .iter()
        .find(|(_, text)| text == "Content")
        .unwrap()
        .0
        .x;
    assert!(content_x > 0.0 && content_x < 160.0);
    assert_eq!(
        frame
            .fills
            .iter()
            .find(|(_, color)| *color == Color::BLACK)
            .unwrap()
            .0
            .width,
        160.0,
    );
    assert!(!ui.focus_widget(1002, false));
}

#[test]
fn jsx_children_keep_optional_and_list_items_in_markup_order() {
    let optional = Some(view! { <Text text="Optional" /> });
    let missing: Option<Node> = None;
    let rows = vec![
        view! { <Text text="First" /> },
        view! { <Text text="Second" /> },
    ];
    let footer = [view! { <Text text="Footer" /> }];
    let root = view! {
        <View class="gap-2">
            <Text text="Start" />
            {optional}
            {missing}
            {rows}
            {footer}
        </View>
    };
    let mut canvas = Recording::default();
    Ui::new().paint(&root, Size::new(240.0, 180.0), &mut canvas);
    let labels: Vec<_> = canvas.text.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(labels, ["Start", "Optional", "First", "Second", "Footer"]);
}

#[test]
fn jsx_text_children_keep_punctuation_and_interpolate_values() {
    let order = 42;
    let root = view! {
        <View class="gap-2">
            <Text>Loading...</Text>
            <Heading level={2}>Order #{order}</Heading>
            {std::iter::once("Sam").map(|name| view! {
                <Text>Hello, {name}! All done.</Text>
            })}
            <Text>{"Ready — 🎬"}</Text>
            <Text text="Existing prop"/>
        </View>
    };
    let mut canvas = Recording::default();
    Ui::new().paint(&root, Size::new(260.0, 220.0), &mut canvas);
    let labels: Vec<_> = canvas.text.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Loading...",
            "Order #42",
            "Hello, Sam! All done.",
            "Ready — 🎬",
            "Existing prop"
        ]
    );
}

#[test]
fn utility_rules_resolve_theme_hover_and_explicit_precedence() {
    let light = view! {
        <Column theme={ffcrate::Theme::Light}>
            <Pressable key={17} width={70.0} class="w-80 h-10 bg-accent hover:bg-accent-hover"/>
        </Column>
    };
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    let size = Size::new(250.0, 120.0);
    ui.paint(&light, size, &mut canvas);
    assert_eq!(
        canvas.fills.last(),
        Some(&(
            Rect::new(0.0, 0.0, 70.0, 40.0),
            ffcrate::Palette::LIGHT.accent
        ))
    );
    ui.event(Event::Pointer(point(1, PointerPhase::Move, 10.0, 15.0, 10)));
    ui.paint(&light, size, &mut canvas);
    assert_eq!(
        canvas.fills.last().unwrap().1,
        ffcrate::Palette::LIGHT.accent_hover
    );
}

#[test]
fn cursor_styles_leave_press_targets_intact_and_follow_editor_state() {
    use ffcrate::{Cursor, classes};

    let tree = Node::column()
        .child(
            Node::pressable().key(10).action(18).height(32.0).child(
                Node::label()
                    .height(32.0)
                    .classes(classes!("cursor-pointer hover:cursor-crosshair"))
                    .text("Open"),
            ),
        )
        .child(Node::input().key(20).height(32.0))
        .child(Node::text_area().key(21).height(32.0))
        .child(Node::input().key(22).height(32.0).enabled(false))
        .child(
            Node::row().height(32.0).cursor(Cursor::Grab).child(
                Node::input()
                    .key(23)
                    .width(60.0)
                    .cursor(Cursor::Default)
                    .classes(classes!("cursor-not-allowed")),
            ),
        );
    let mut ui = Ui::new();
    let size = Size::new(240.0, 180.0);
    ui.paint(&tree, size, &mut Recording::default());
    assert_eq!(ui.cursor_at(Point::new(12.0, 12.0)), Cursor::Pointer);
    assert_eq!(ui.cursor_at(Point::new(12.0, 47.0)), Cursor::Text);
    assert_eq!(ui.cursor_at(Point::new(12.0, 80.0)), Cursor::Text);
    assert_eq!(ui.cursor_at(Point::new(12.0, 112.0)), Cursor::Default);
    assert_eq!(ui.cursor_at(Point::new(12.0, 144.0)), Cursor::Default);
    assert_eq!(ui.cursor_at(Point::new(90.0, 144.0)), Cursor::Grab);

    assert!(
        ui.event(Event::Pointer(point(1, PointerPhase::Move, 12.0, 12.0, 1)))
            .redraw
    );
    ui.paint(&tree, size, &mut Recording::default());
    assert_eq!(ui.cursor_at(Point::new(12.0, 12.0)), Cursor::Crosshair);
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 12.0, 12.0, 2)));
    let response = ui.event(Event::Pointer(point(1, PointerPhase::Up, 12.0, 12.0, 3)));
    assert!(
        response
            .actions
            .iter()
            .any(|action| action.id == 18 && action.kind == ActionKind::Press)
    );
}

#[test]
fn every_theme_color_references_a_published_scale_shade() {
    use ffcrate::{ColorRole, Hue, Theme};

    for theme in [Theme::Light, Theme::Dark] {
        for role in ColorRole::ALL {
            let (hue, step) = role.shade(theme);
            assert!(Hue::ALL.contains(&hue) && hue.steps().contains(&step));
            let resolved = role.resolve(theme);
            assert_eq!(resolved.with_alpha(255), hue.color(step));
            let alpha = match role {
                ColorRole::Ripple => 52,
                ColorRole::ProgressStripe => 48,
                ColorRole::Shadow => 96,
                ColorRole::InspectTint => 44,
                _ => 255,
            };
            assert_eq!(resolved.a, alpha);
        }
    }
    assert_eq!(Theme::Light.palette().surface, Hue::Neutral.color(0));
    assert_eq!(Theme::Light.palette().on_accent, Hue::Neutral.color(0));
    assert_eq!(Hue::Neutral.color(0), Color::WHITE);
    assert_eq!(Hue::Neutral.color(1000), Color::BLACK);
}

#[test]
fn custom_virtual_rows_only_paint_the_visible_slice() {
    let root = Node::virtual_rows()
        .key(389)
        .height(100.0)
        .row_height(25.0)
        .overscan(1)
        .children((0..600).map(|n| Node::label().text(n.to_string())));
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    let size = Size::new(250.0, 100.0);
    ui.paint(&root, size, &mut canvas);
    assert_eq!(ui.layout_rows(), 5);
    ui.event(Event::Wheel {
        position: Point::new(20.0, 20.0),
        dx: 0.0,
        dy: 250.0,
    });
    canvas.text.clear();
    ui.paint(&root, size, &mut canvas);
    assert_eq!(ui.layout_rows(), 6);
    assert_eq!(canvas.text[0].1, "10");
}

#[test]
fn indexed_feed_keeps_full_extent_with_a_mounted_slice_and_text_shortcuts() {
    let slice = |first| {
        Node::indexed_feed(
            398,
            250_000,
            first,
            20.0,
            (first..first + 16).map(|row| Node::label().text(row.to_string())),
        )
        .unwrap()
        .height(100.0)
        .initial_feed_offset(20.0 * 100_000.0)
        .on_feed_viewport(81)
        .feed_selection_actions(82, 83)
        .scrollbar(ffcrate::ScrollbarVisibility::Always)
    };
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    let size = Size::new(220.0, 100.0);
    ui.paint(&slice(99_995), size, &mut canvas);
    assert_eq!(canvas.text[0].1, "100000");
    assert!(ui.layout_rows() < 16);
    let views = ui.event(Event::Tick(100)).actions;
    let initial = views
        .iter()
        .find_map(ffcrate::FeedViewport::from_action)
        .unwrap();
    assert_eq!(initial.extent, 5_000_000.0);
    assert_eq!(initial.offset, 2_000_000.0);
    assert!(ui.focus_widget(398, false));
    let copy = ui.event(Event::Key {
        key: Key::C,
        modifiers: Modifiers {
            shortcut: true,
            ..Modifiers::default()
        },
    });
    assert!(copy.actions.iter().any(|action| action.id == 82));
    ui.event(Event::Key {
        key: Key::End,
        modifiers: Modifiers::default(),
    });
    canvas.text.clear();
    ui.paint(&slice(249_984), size, &mut canvas);
    assert_eq!(canvas.text.last().unwrap().1, "249999");
}

#[test]
fn compiled_hooks_keep_named_slots_when_reordered_and_isolate_windows() {
    use ffcrate::{
        Action, Model, Scene, View, WindowCommand, component,
        hooks::{ComponentScene, Scope},
    };
    #[component]
    fn first(cx: &mut Scope<'_>) -> Node {
        let count = use_state(|| 0_u32);
        let next: u64 = on_press(|event| count.update(event, |value| value + 1));
        assert_eq!(next, cx.action("next"));
        Node::pressable()
            .action(next)
            .child(Node::label().text(count.get().to_string()))
    }
    #[component]
    fn reordered(cx: &mut Scope<'_>) -> Node {
        let _new = use_state(|| false);
        let count = use_state(|| 0_u32);
        Node::label().text(count.get().to_string())
    }
    let first = ComponentScene::new(11, first);
    let reordered = ComponentScene::new(11, reordered);
    let mut model = Model::default();
    let window = View {
        window: 1,
        route: String::new(),
    };
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    let size = Size::new(200.0, 120.0);
    ui.paint(&first.view(&model, &window), size, &mut canvas);
    ui.event(Event::Pointer(point(1, PointerPhase::Down, 10.0, 10.0, 10)));
    let mut action: Action = ui
        .event(Event::Pointer(point(1, PointerPhase::Up, 10.0, 10.0, 11)))
        .actions
        .remove(0);
    action.window = 1;
    first.update(&mut model, &action, &mut Vec::<WindowCommand>::new());
    ui.paint(&reordered.view(&model, &window), size, &mut canvas);
    assert_eq!(canvas.text.last().unwrap().1, "1");
    ui.paint(
        &reordered.view(
            &model,
            &View {
                window: 2,
                route: String::new(),
            },
        ),
        size,
        &mut canvas,
    );
    assert_eq!(canvas.text.last().unwrap().1, "0");
}

#[test]
fn view_children_accept_iterators_and_optional_branches_with_stable_action_keys() {
    let calls = std::cell::Cell::new(0);
    let action = || {
        calls.set(calls.get() + 1);
        805
    };
    let source = [("One", 801), ("Two", 802)];
    let rows = source
        .iter()
        .map(|&(text, key)| view! { <Text key={key} text={text}/> });
    let enabled = false;
    let root = view! {
        <View>
            {rows}
            {if enabled { <Text text="Hidden"/> }}
            {if enabled { <Text text="Unchosen"/> } else { <Text text="Shown"/> }}
            <Button action={action()} label="Default key"/>
            <Button key={807} action={806} label="Explicit key"/>
        </View>
    };
    assert_eq!(calls.get(), 1);
    let mut ui = Ui::new();
    let mut canvas = Recording::default();
    ui.paint(&root, Size::new(260.0, 220.0), &mut canvas);
    let text: Vec<_> = canvas.text.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(&text[..3], &["One", "Two", "Shown"]);
    assert!(!text.contains(&"Hidden"));
    for (key, action) in [(805, 805), (807, 806)] {
        let press = ui
            .accessibility_action(key, ffcrate::AccessibilityAction::Activate)
            .unwrap();
        assert_eq!(press.actions[0].id, action);
    }
}

#[test]
fn gesture_options_preserve_default_fields_and_normalize_ranges() {
    let vertical = [-10.0, 10.0];
    let actual = ffcrate::gesture_config! {
        pan_activation_x: [12.0, -12.0],
        pan_failure_y: vertical,
        max_pointers: 1,
    };
    let expected = ffcrate::GestureConfig {
        pan_activation_x: Some(ffcrate::GestureRange::new(-12.0, 12.0)),
        pan_failure_y: Some(ffcrate::GestureRange::new(-10.0, 10.0)),
        max_pointers: 1,
        ..ffcrate::GestureConfig::default()
    };
    assert_eq!(actual, expected);
    assert_eq!(
        ffcrate::gesture_config! {},
        ffcrate::GestureConfig::default()
    );
}

#[test]
fn viewport_and_container_variants_resolve_the_first_canvas_frame() {
    let tree = view! {
        <View class="pt-1 max-md:pt-2 md:pt-3 lg:pt-4">
            <View class="@container h-16" width={448.0}>
                <Text text="Container" class="pl-1 @sm:pl-4 @md:pl-6"/>
            </View>
            <View class="@container h-16" width={320.0}>
                <Text text="Narrow" class="pl-1 @sm:pl-4"/>
            </View>
        </View>
    };
    let paint = |window_width| {
        let mut record = Recording::default();
        Ui::new().paint(&tree, Size::new(window_width, 200.0), &mut record);
        (record.text[0].0, record.text[1].0)
    };
    let (container, narrow) = paint(700.0);
    let (medium, _) = paint(768.0);
    let (wide, _) = paint(1024.0);
    assert_eq!(container.x, 24.0);
    assert_eq!(narrow.x, 4.0);
    assert_eq!(medium.y - container.y, 4.0);
    assert_eq!(wide.y - medium.y, 4.0);
}

#[test]
fn grid_placement_and_automatic_scrolling_use_the_requested_axes() {
    let grid = view! {
        <Grid class="grid-cols-3 grid-rows-2">
            <View class="col-start-2 col-span-2 row-start-1 bg-red-500"/>
            <View class="row-span-2 bg-blue-500"/>
            <View class="col-start-2 row-start-2 bg-green-500"/>
        </Grid>
    };
    let mut record = Recording::default();
    let mut ui = Ui::new();
    ui.paint(&grid, Size::new(300.0, 100.0), &mut record);
    let rect = |paint| {
        record
            .fills
            .iter()
            .find(|(_, color)| *color == paint)
            .unwrap()
            .0
    };
    assert_eq!(
        rect(ffcrate::Hue::Red.color(500)),
        Rect::new(100.0, 0.0, 200.0, 50.0)
    );
    assert_eq!(
        rect(ffcrate::Hue::Blue.color(500)),
        Rect::new(0.0, 0.0, 100.0, 100.0)
    );
    assert_eq!(
        rect(ffcrate::Hue::Green.color(500)),
        Rect::new(100.0, 50.0, 100.0, 50.0)
    );

    let scroller = view! {
        <View class="overflow-auto">
            <View height={80.0}/>
            <Text text="Below the fold"/>
        </View>
    };
    ui.paint(&scroller, Size::new(180.0, 40.0), &mut Recording::default());
    let wheel = ui.event(Event::Wheel {
        position: Point::new(10.0, 10.0),
        dx: 0.0,
        dy: 80.0,
    });
    assert!(wheel.redraw);
}

#[test]
fn edge_padding_uses_reading_direction_and_border_width_reserves_space() {
    let panel = view! {
        <View class="border-2 border-red-500 ring-2 ring-blue-500 ps-3 pt-1">
            <Text text="Label" text_align={ffcrate::TextAlign::Left}/>
        </View>
    };
    let mut record = Recording::default();
    Ui::new().paint(&panel, Size::new(100.0, 30.0), &mut record);
    assert_eq!(record.text[0].0.x, 14.0);
    assert!(
        record
            .fills
            .iter()
            .any(|(rect, color)| rect.height == 2.0 && *color == ffcrate::Hue::Red.color(500))
    );
    #[cfg(feature = "i18n")]
    {
        let mut rtl = Recording::default();
        let panel = panel.reading_direction(ffcrate::i18n::TextDirection::Rtl);
        Ui::new().paint(&panel, Size::new(100.0, 30.0), &mut rtl);
        let label_width = rtl.measure_text("Label", "", 15.0, false);
        assert_eq!(rtl.text[0].0.x + label_width, 100.0 - 14.0);
    }
}

#[test]
fn overflow_auto_keeps_horizontal_and_vertical_offsets_independent() {
    let scroll = view! {
        <View class="overflow-auto">
            <View class="bg-blue-500" width={300.0} height={180.0}/>
        </View>
    };
    let mut ui = Ui::new();
    let size = Size::new(100.0, 60.0);
    let at = Point::new(10.0, 10.0);
    let blue = ffcrate::Hue::Blue.color(500);
    let frame = |ui: &mut Ui| {
        let mut canvas = Recording::default();
        ui.paint(&scroll, size, &mut canvas);
        canvas
            .fills
            .iter()
            .find(|(_, color)| *color == blue)
            .unwrap()
            .0
    };
    assert_eq!(frame(&mut ui), Rect::new(0.0, 0.0, 300.0, 180.0));
    assert!(
        ui.event(Event::Wheel {
            position: at,
            dx: 36.0,
            dy: 0.0
        })
        .redraw
    );
    assert_eq!(frame(&mut ui), Rect::new(-36.0, 0.0, 300.0, 180.0));
    assert!(
        ui.event(Event::Wheel {
            position: at,
            dx: 0.0,
            dy: 30.0
        })
        .redraw
    );
    assert_eq!(frame(&mut ui), Rect::new(-36.0, -30.0, 300.0, 180.0));
}
