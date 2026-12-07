use crate::*;

fn illustration(model: &Model, height: f32) -> Node {
    Node::picture()
        .src(model.get("image"))
        .height(height)
        .fit(ImageFit::Cover)
        .background_role(Field)
}

pub(crate) fn overview(model: &Model, view: &View, platform: catalog::Platform) -> Vec<Node> {
    let count = model.number("presses");
    let artwork = illustration(model, 166.0);
    let open_window = if platform != catalog::Platform::Web {
        button("Open a second window", OPEN, true)
    } else {
        view! { <Spacer/> }
    };
    let preview = view! {
        <Row gap={15.0}>
            <Column flex={1.0} padding={20.0} gap={10.0} radius={12.0} class="bg-accent-soft">
                <Text text={"SHARED COMPONENTS"} font_size={10.0} color_role={Accent} bold={true} />
                <Text text={"FFCrate Storybook"} font_size={27.0} color_role={Text} bold={true} />
                <Text text={"One component tree, rendered on desktop, phones and in the browser."}
                      font_size={13.0} color_role={Secondary} wrap={true} />
                {open_window}
            </Column>
            <Column flex={1.0} background_role={Field} radius={12.0}>
                {artwork}
            </Column>
        </Row>
    };
    let direction = if platform == catalog::Platform::Mobile {
        ffcrate::Direction::Column
    } else {
        ffcrate::Direction::Row
    };
    let press = Node::column()
        .gap(8.0)
        .child(button("Press me", PRESS, false))
        .child(label(
            format!("{count} {}", if count == 1 { "press" } else { "presses" }),
            13.0,
            Positive,
        ));
    let form_value = model.get(&field_key(view.window, EDIT));
    let form = Node::column()
        .gap(8.0)
        .child(field(form_value, "Type something…", 702, EDIT, false))
        .child(caption("Enter submits the field."));
    vec![
        preview.direction(direction),
        Node::view().direction(direction).gap(15.0).children([
            card(
                "Pressable",
                "Activates on pointer release or with Enter and Space.",
                press,
            )
            .flex(1.0),
            card(
                "Input",
                "Keyboard focus and editing stay with a stable widget key.",
                form,
            )
            .flex(1.0),
        ]),
    ]
}

pub(crate) fn gestures(model: &Model) -> Vec<Node> {
    let count = model.number("presses");
    let last = match model.get("gesture") {
        "" => "Waiting for a gesture",
        value => value,
    };
    let sample = Node::detector()
        .key(701)
        .action(GESTURE)
        .gestures(Gesture::TAP | Gesture::PAN | Gesture::PINCH | Gesture::LONG_PRESS)
        .gesture_config(GestureConfig {
            composition: GestureComposition::Simultaneous,
            ..GestureConfig::default()
        })
        .on_gesture(Gesture::ROTATION, GesturePhase::Changed, ROTATE)
        .height(198.0)
        .padding(20.0)
        .gap(12.0)
        .background_role(Field)
        .border_role(Border)
        .radius(10.0)
        .child(title("Gesture pad", 21.0))
        .child(caption(
            "Drag, hold, or use two fingers to pinch and rotate.",
        ))
        .child(label(last, 14.0, Positive));
    let tap = button("Tap, double-tap or hold", PRESS, true)
        .gestures(Gesture::TAP | Gesture::LONG_PRESS)
        .on_gesture(Gesture::DOUBLE_TAP, GesturePhase::Ended, DOUBLE);
    let horizontal = gesture_pad(
        720,
        "Horizontal pan and right fling",
        "Move sideways to activate. Vertical movement fails before activation.",
    )
    .gestures(Gesture::NONE)
    .gesture_config(GestureConfig {
        pan_distance: 12.0,
        pan_activation_x: Some(GestureRange::new(-12.0, 12.0)),
        pan_failure_y: Some(GestureRange::new(-16.0, 16.0)),
        fling_direction: FlingDirection::Right,
        composition: GestureComposition::Simultaneous,
        ..GestureConfig::default()
    })
    .on_gesture(Gesture::PAN, GesturePhase::Began, HORIZONTAL)
    .on_gesture(Gesture::PAN, GesturePhase::Changed, HORIZONTAL)
    .on_gesture(Gesture::PAN, GesturePhase::Ended, HORIZONTAL)
    .on_gesture(Gesture::FLING, GesturePhase::Ended, FLING)
    .child(label(model.get("gesture.horizontal"), 13.0, Positive));
    let manual = gesture_pad(
        721,
        "Draw an L",
        "Move right, then down while holding the pointer. The recognizer uses raw pointer events.",
    )
    .gestures(Gesture::NONE)
    .on_pointer(RAW)
    .child(label(model.get("gesture.manual"), 13.0, Positive));
    let hover = gesture_pad(
        722,
        "Hover",
        "Enter and leave this pad with a mouse or trackpad.",
    )
    .gestures(Gesture::NONE)
    .on_gesture(Gesture::HOVER, GesturePhase::Began, HOVER)
    .on_gesture(Gesture::HOVER, GesturePhase::Ended, HOVER)
    .child(label(model.get("gesture.hover"), 13.0, Positive));
    vec![
        sample,
        card(
            "Pressable",
            "Pressable delegates pointer recognition to GestureDetector.",
            Node::column().gap(8.0).child(tap).child(label(
                format!("Presses: {count}"),
                13.0,
                Positive,
            )),
        ),
        horizontal,
        manual,
        hover,
    ]
}

fn gesture_pad(key: u64, name: &str, instructions: &str) -> Node {
    Node::detector()
        .key(key)
        .height(132.0)
        .padding(14.0)
        .gap(7.0)
        .radius(9.0)
        .background_role(Field)
        .border_role(Border)
        .child(title(name, 16.0))
        .child(caption(instructions))
}

pub(crate) fn manual_gesture(model: &mut Model, action: &Action) {
    let Some(pointer) = action.pointer else {
        return;
    };
    let key = |field| format!("gesture:manual:{}:{field}", action.window);
    match pointer.phase {
        PointerPhase::Down => {
            model.set(key("id"), pointer.id.to_string());
            model.set(key("x"), pointer.position.x.to_string());
            model.set(key("y"), pointer.position.y.to_string());
            model.set("gesture.manual", "Tracking horizontal stroke");
        }
        PointerPhase::Move if model.get(&key("id")).parse::<u32>() == Ok(pointer.id) => {
            let x = model.get(&key("x")).parse::<f32>().unwrap_or_default();
            let y = model.get(&key("y")).parse::<f32>().unwrap_or_default();
            let (dx, dy) = (pointer.position.x - x, pointer.position.y - y);
            if model.get("gesture.manual") == "Tracking horizontal stroke"
                && dx >= 36.0
                && dy.abs() < 20.0
            {
                model.set("gesture.manual", "Now draw down");
            } else if model.get("gesture.manual") == "Now draw down" && dy >= 30.0 && dx > 22.0 {
                model.set("gesture.manual", "L recognized");
            }
        }
        PointerPhase::Up | PointerPhase::Cancel
            if model.get(&key("id")).parse::<u32>() == Ok(pointer.id) =>
        {
            model.set(key("id"), "");
            if model.get("gesture.manual") != "L recognized"
                || pointer.phase == PointerPhase::Cancel
            {
                model.set("gesture.manual", "Try drawing the two strokes again");
            }
        }
        _ => {}
    }
}

pub(crate) fn layout_examples() -> Vec<Node> {
    let tile = |name: &str, color: ColorRole| {
        Node::column()
            .height(61.0)
            .padding(13.0)
            .radius(8.0)
            .background_role(color)
            .child(title(name, 13.0))
    };
    vec![
        card(
            "Flex proportions",
            "A fixed basis beside an item that can grow and shrink.",
            Node::view()
                .direction(ffcrate::Direction::Row)
                .gap(10.0)
                .child(
                    tile("Basis 140 px", ColorRole::AccentSoft)
                        .flex_basis(ffcrate::Basis::Pixels(140.0)),
                )
                .child(
                    tile("Grows and shrinks", ColorRole::PositiveSoft)
                        .flex_grow(1.0)
                        .flex_shrink(1.0)
                        .flex_basis(ffcrate::Basis::Pixels(128.0)),
                ),
        ),
        card(
            "Wrapped flex lines",
            "Grow the gap on one axis and distribute space across each row.",
            view! {
                <View width={340.0} class="flex-row flex-wrap gap-x-3 gap-y-2 justify-between items-center">
                    {tile("Research", ColorRole::AccentSoft).width(140.0)}
                    {tile("Cutting", ColorRole::PositiveSoft).width(140.0)}
                    {tile("Finishing", ColorRole::Selection).width(140.0)}
                    {tile("Packing", ColorRole::Control).width(140.0)}
                </View>
            },
        ),
        card(
            "Grid",
            "Fixed and fractional tracks with automatic row heights.",
            Node::view()
                .display(ffcrate::Layout::Grid)
                .gap(10.0)
                .columns([Track::Pixels(135.0), Track::Fr(1.0), Track::Fr(2.0)])
                .children([
                    tile("135 px", ColorRole::AccentSoft),
                    tile("1 fr", ColorRole::PositiveSoft),
                    tile("2 fr", ColorRole::Selection),
                    tile("Row 2", Field),
                    tile("Row 2", ColorRole::Control),
                    tile("Row 2", Sidebar),
                ]),
        ),
    ]
}

pub(crate) fn lists(model: &Model, platform: catalog::Platform) -> Vec<Node> {
    use ffcrate::{Direction, Hue, Point, Theme};
    let fade = ScrollEdgeFade::new(22.0).color_role(Field);
    let list = Node::flash_list()
        .key(711)
        .action(ITEM)
        .scrollbar(ScrollbarVisibility::Always)
        .height(350.0)
        .row_height(48.0)
        .overscan(3)
        .numbered(12_000, "Order")
        .background_role(Field)
        .color_role(Text)
        .content_padding(Edges::all(7.0))
        .scroll_edge_fade(fade)
        .radius(8.0);
    let scroll = Node::scroll_view()
        .key(712)
        .height(350.0)
        .gap(8.0)
        .content_padding(Edges::all(9.0))
        .scroll_edge_fade(fade)
        .background_role(Field)
        .radius(8.0)
        .children((1..=15).map(|index| {
            Node::column()
                .height(47.0)
                .background_role(Surface)
                .radius(6.0)
                .padding(12.0)
                .child(label(format!("Work centre {index}"), 14.0, Text))
        }));
    let selected = match model.get("selected") {
        "" => "Select an order",
        value => value,
    };
    let gradients = Node::scroll_view()
        .key(713)
        .accessible_name("Gradient examples")
        .direction(Direction::Row)
        .height(134.0)
        .gap(10.0)
        .content_padding(Edges::all(10.0))
        .scrollbar(ScrollbarVisibility::Always)
        .scroll_edge_fade(fade)
        .background_role(Field)
        .radius(8.0)
        .children([
            ("Steel", Hue::Steel, Hue::Indigo),
            ("Lagoon", Hue::Cyan, Hue::Teal),
            ("Forest", Hue::Teal, Hue::Emerald),
            ("Copper", Hue::Copper, Hue::Amber),
            ("Orchid", Hue::Violet, Hue::Fuchsia),
            ("Dusk", Hue::Indigo, Hue::Rose),
        ].into_iter().map(|(name, first, last)| {
            let colors = if appearance::theme(model) == Theme::Dark {
                [first.color(950), first.color(800), last.color(700)]
            } else {
                [first.color(50), first.color(200), last.color(300)]
            };
            view! {
                <LinearGradient colors={colors} start={Point::new(0.0, 0.22)} end={Point::new(1.0, 0.76)}
                    locations={&[0.0, 0.46, 1.0]} width={206.0} height={96.0} padding={13.0} radius={10.0}>
                    {title(name, 17.0)}
                </LinearGradient>
            }
        }));
    let direction = if platform == catalog::Platform::Mobile {
        Direction::Column
    } else {
        Direction::Row
    };
    let earlier = model.number("feed.earlier").min(60) as u64;
    let later = model.number("feed.later").min(60) as u64;
    let feed = Node::anchored_feed(
        44_010,
        (100 - earlier..116 + later).map(|id| {
            let height = if id % 3 == 0 { 62.0 } else { 42.0 };
            ffcrate::FeedRow::new(
                44_100 + id,
                height,
                Node::view()
                    .padding(10.0)
                    .gap(3.0)
                    .background_role(if id % 2 == 0 { Surface } else { Field })
                    .child(label(format!("Message {id}"), 14.0, Text))
                    .children((id % 3 == 0).then(|| caption("A longer entry in the feed."))),
            )
        }),
    )
    .unwrap()
    .height(220.0)
    .overscan(3)
    .content_padding(Edges::all(7.0))
    .scroll_edge_fade(fade)
    .background_role(Field)
    .radius(8.0)
    .accessible_name("Message feed");
    let feed = Node::view()
        .gap(10.0)
        .child(
            Node::row()
                .gap(8.0)
                .child(button("Load earlier", FEED_EARLIER, false))
                .child(button("Load later", FEED_LATER, false)),
        )
        .child(feed);
    let album_width = if platform == catalog::Platform::Mobile {
        286.0
    } else {
        340.0
    };
    let album = ffcrate::Mosaic::new(album_width)
        .layout(&[1.4, 1.0, 0.8, 1.2, 1.9])
        .unwrap();
    let album = album.images((0..5).map(|_| model.get("image"))).unwrap();
    vec![
        label(selected, 14.0, Positive),
        Node::view().direction(direction).gap(15.0).children([
            card(
                "FlashList",
                "Fixed-height rows, configurable overscan and an always-visible scrollbar.",
                list,
            )
            .flex(1.0),
            card(
                "ScrollView",
                "Arbitrary children and the default automatic scrollbar.",
                scroll,
            )
            .flex(1.0),
        ]),
        card(
            "Anchored feed",
            "Scroll inside the feed and load earlier messages to keep your place.",
            feed,
        ),
        card("Media album", "", album),
        card(
            "Linear gradient",
            "Scroll across the samples to see the fade at each end.",
            gradients,
        ),
    ]
}

pub(crate) fn forms(model: &Model, view: &View) -> Vec<Node> {
    let name = model.get(&field_key(view.window, EDIT));
    let notes = model.get(&field_key(view.window, NOTES));
    vec![
        card(
            "Operator",
            "Single line. Enter emits Submit.",
            field(name, "Your name", 702, EDIT, false),
        ),
        card(
            "Project notes",
            "Multi-line entry. Enter adds a new line.",
            field(notes, "Add a note for the reviewer…", 704, NOTES, true),
        ),
        label(
            format!("{} characters in notes", notes.chars().count()),
            13.0,
            Positive,
        ),
    ]
}

pub(crate) fn media(model: &Model) -> Vec<Node> {
    let fit = if model.get("contain") == "yes" {
        ImageFit::Contain
    } else {
        ImageFit::Cover
    };
    let family = model.get("custom_font");
    vec![
        card(
            "Image",
            "PNG artwork. Switch between cover and contain to inspect clipping.",
            Node::column()
                .gap(10.0)
                .child(
                    Node::picture()
                        .src(model.get("image"))
                        .height(225.0)
                        .fit(fit)
                        .background_role(Field),
                )
                .child(button("Switch image fit", SWITCH_FIT, false)),
        ),
        card(
            "Custom font",
            if family.is_empty() {
                "The system font is active."
            } else {
                "This face is registered for this process."
            },
            label("FFCrate 0123456789", 30.0, Accent)
                .font(family)
                .height(46.0),
        ),
    ]
}

pub(crate) fn window_actions() -> Vec<Node> {
    vec![card(
        "Window controls",
        "Fullscreen also has the F11 shortcut.",
        Node::row().gap(10.0).children([
            button("Open a second window", OPEN, true),
            button("Toggle fullscreen", FULL, false),
        ]),
    )]
}
