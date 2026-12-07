#![cfg(feature = "web")]

use ffcrate::{ColorRole, Hue, Node, Semantic, Theme, classes, web::Dom};

#[test]
fn browser_file_requests_deliver_metadata_and_distinguish_cancel_from_failure() {
    use ffcrate::{
        Action, ActionKind, FileDialog, Model, PhotoPicker, Scene, View, WindowCommand,
        web::Session,
    };

    struct Chooser;
    impl Scene for Chooser {
        fn view(&self, _: &Model, _: &View) -> Node {
            Node::column()
        }
        fn update(&self, model: &mut Model, action: &Action, _: &mut Vec<WindowCommand>) {
            assert_eq!((action.target, action.window), (0, 4));
            match action.kind {
                ActionKind::FilesSelected => {
                    let file = action.selected_files().pop().unwrap();
                    model.set("result", file.name);
                    assert_eq!(file.size, Some(13));
                    assert_eq!(file.media_type.as_deref(), Some("image/png"));
                }
                ActionKind::FilesCancelled => model.set("result", "cancelled"),
                ActionKind::TaskFailed => model.set("result", &action.value),
                _ => panic!("unexpected picker action"),
            }
        }
    }
    let mut session = Session::new(
        Chooser,
        Model::default(),
        View {
            window: 4,
            route: "/".into(),
        },
    );
    let documents = FileDialog::open("Documents", &["txt"]);
    assert!(session.begin_file_picker(11, documents.clone(), None));
    assert!(!session.begin_file_picker(12, documents.clone(), None));
    assert!(session.file_picker_result(12, Ok("")).is_none());
    assert!(session.file_picker_result(11, Ok("")).is_some());
    assert_eq!(session.model().get("result"), "cancelled");
    assert!(session.file_picker_result(11, Ok("")).is_none());
    assert!(!session.begin_file_picker(12, documents.save("report.txt"), None));

    let photos = PhotoPicker::new("Images").limit(2).file_dialog();
    let first = "sample.png\0blob:https://example.invalid/one\0image/png\0";
    assert!(session.begin_file_picker(13, photos.clone(), Some(2)));
    assert!(
        session
            .file_picker_result(13, Ok(&format!("{first}13")))
            .is_some()
    );
    assert_eq!(session.model().get("result"), "sample.png");

    assert!(session.begin_file_picker(14, photos, Some(2)));
    let second = "photo.jpg\0blob:https://example.invalid/two\0image/jpeg\0";
    let third = "photo.jpg\0blob:https://example.invalid/three\0image/jpeg\0";
    let payload = format!("{first}13\0{second}8\0{third}27");
    let released = session.file_picker_result(14, Ok(&payload)).unwrap();
    assert_eq!(released.len(), 3);
    assert!(
        released
            .iter()
            .all(|command| matches!(command, WindowCommand::ReleaseFile(_)))
    );
    assert_eq!(session.model().get("result"), "Select at most 2 files");
}

#[test]
fn web_sortables_accept_only_current_items_and_send_a_typed_reorder() {
    use ffcrate::{
        Action, Model, Scene, View, WindowCommand,
        dnd::{Mode, Sortable},
        web::Session,
    };

    struct Board;
    impl Scene for Board {
        fn view(&self, _: &Model, _: &View) -> Node {
            let first = Sortable::new(81, 91, Mode::Swap);
            let second = Sortable::new(82, 92, Mode::Move);
            let part = |group: Sortable, item, label| {
                group.item(
                    item,
                    Node::column().child(group.handle(item, item + 100, label)),
                )
            };
            Node::column()
                .child(first.container(Node::column().children([
                    part(first, 1, "A"),
                    part(first, 2, "B"),
                    part(first, 3, "C").enabled(false),
                ])))
                .child(second.container(Node::column().child(part(second, 4, "D"))))
        }
        fn update(&self, model: &mut Model, action: &Action, _: &mut Vec<WindowCommand>) {
            let change = action.reorder().unwrap();
            model.set(
                "drop",
                format!(
                    "{}:{}:{}:{}",
                    action.window,
                    change.source,
                    change.target,
                    change.mode.name()
                ),
            );
        }
    }

    let view = View {
        window: 12,
        route: "/".into(),
    };
    let html = Dom::new(&Board.view(&Model::default(), &view)).html();
    assert!(html.contains("data-ff-sort-group=\"81\""));
    assert!(html.contains("data-ff-sort-handle=\"1\""));
    assert!(html.contains("aria-keyshortcuts"));
    let mut host = Session::new(Board, Model::default(), view);
    host.render();
    for (group, source, target) in [(81, 1, 3), (81, 1, 4), (81, 4, 1), (81, 1, 1)] {
        assert!(host.reorder(group, source, target).is_none());
    }
    assert_eq!(host.model().get("drop"), "");
    assert!(host.reorder(81, 1, 2).is_some());
    assert_eq!(host.model().get("drop"), "12:1:2:swap");
}

#[test]
fn gradient_views_keep_their_explicit_stops_and_scroll_overlays_in_server_html() {
    use ffcrate::{Color, Direction, Edges, Point, ScrollEdgeFade, view};
    let gradient = view! {
        <LinearGradient colors={[Color::BLACK, Color::WHITE]} start={Point::new(0.1, 0.2)}
            end={Point::new(0.9, 0.8)} locations={&[0.2, 0.75]} width={180.0} height={60.0}>
            <Text text={"Gradient label"} />
        </LinearGradient>
    };
    let tree = Node::scroll_view()
        .direction(Direction::Row)
        .content_padding(Edges::axes(10.0, 12.0))
        .scroll_edge_fade(ScrollEdgeFade::new(18.0))
        .child(gradient);
    let html = Dom::new(&tree).html();
    assert!(html.contains("data-ff-scroll-edge=\"horizontal\""));
    assert!(html.contains("data-ff-scroll-edge-overlay"));
    assert!(html.contains("padding:12px 10px 12px 10px"));
    assert!(html.contains("x1=&#39;0.1&#39;%20y1=&#39;0.2&#39;"));
    assert!(html.contains("offset=&#39;0.75&#39;"));
    assert!(html.contains("Gradient label"));
}

#[cfg(feature = "i18n")]
#[test]
fn rtl_direction_survives_projecting_layers_outside_their_parent() {
    use ffcrate::{GlobalId, Popup, i18n::TextDirection};

    let scope = Node::column()
        .reading_direction(TextDirection::Rtl)
        .child(
            Node::pressable()
                .key(5)
                .action(11)
                .child(Node::label().text("פתחו")),
        )
        .child(Popup::new(
            GlobalId::new(20),
            5,
            Node::column().child(Node::input().key(7).placeholder("نص")),
        ));
    let html = Dom::new(&Node::column().child(scope)).html();
    assert_eq!(html.matches("dir=\"rtl\"").count(), 2);
    assert!(html.contains("dir=\"auto\""));
}

#[test]
fn media_panel_retains_the_player_and_application_across_rotation() {
    use ffcrate::{
        DeviceOrientation, Edges, GlobalId, MediaKind, MediaPanel, MediaPosition, Orientation,
        ScreenOrientation, Size,
    };

    let draw = |width, height, screen, position| {
        let panel = MediaPanel::new(GlobalId::new(31), MediaKind::Floating, position)
            .fullscreen_on_rotation(true);
        let orientation = Orientation {
            screen,
            device: DeviceOrientation::LandscapeLeft,
            rotation: None,
        };
        let layout = panel.layout(Size::new(width, height), Edges::all(8.0), orientation);
        Dom::new(&panel.render_with_controls(
            layout,
            Node::input().key(32).text("Draft"),
            Node::picture().key(33).src("/preview.png"),
            Node::label().text("Player controls"),
        ))
    };
    let mid = draw(
        390.0,
        780.0,
        ScreenOrientation::Portrait,
        MediaPosition::Mid,
    );
    let full = draw(
        780.0,
        390.0,
        ScreenOrientation::Landscape,
        MediaPosition::Mid,
    );
    let patches = full.patches(&mid);
    assert!(patches.contains("inert"));
    assert!(!patches.contains("\"create\"") && !patches.contains("\"remove\""));
    let hidden = draw(
        390.0,
        780.0,
        ScreenOrientation::Portrait,
        MediaPosition::Hidden,
    );
    let patches = hidden.patches(&mid);
    assert!(patches.contains("opacity:0") && patches.contains("height 260ms"));
    assert!(!patches.contains("\"create\"") && !patches.contains("\"remove\""));
}

#[test]
fn unified_view_projects_flex_and_grid_classes_to_the_dom() {
    use ffcrate::view;
    let flex = view! {
        <View class="flex flex-row-reverse flex-wrap gap-y-3 gap-x-2 justify-evenly items-center">
            <View class="grow-2 shrink basis-1/2 self-end"/>
        </View>
    };
    let html = Dom::new(&flex).html();
    for property in [
        "flex-direction:row-reverse",
        "flex-wrap:wrap",
        "gap:12px 8px",
        "justify-content:space-evenly",
        "align-items:center",
        "flex-grow:2",
        "flex-basis:50%",
        "flex-shrink:1",
        "align-self:flex-end",
    ] {
        assert!(html.contains(property), "{property}");
    }
    let grid = Dom::new(&Node::view().classes(classes!("grid grid-cols-3 grid-rows-2"))).html();
    assert!(grid.contains("display:grid"));
    assert!(grid.contains("grid-template-columns:repeat(3,minmax(0,1fr))"));
    assert!(grid.contains("grid-template-rows:repeat(2,minmax(0,1fr))"));
}

#[test]
fn dom_projects_text_cursors_and_compiled_cursor_utilities() {
    use ffcrate::{Cursor, view};

    let tree = view! {
        <Column cursor={Cursor::Grab}>
            <Input key={81}/>
            <TextArea key={82}/>
            <Input key={83} enabled={false}/>
            <Field key={84} action={94} label="Read label" cursor={Cursor::Crosshair}/>
            <View key={85} class="cursor-pointer hover:cursor-ew-resize"/>
        </Column>
    };
    let dom = Dom::new(&tree);
    let html = dom.html();
    assert_eq!(html.matches("cursor:text").count(), 2);
    for cursor in ["grab", "default", "crosshair", "pointer"] {
        assert!(html.contains(&format!("cursor:{cursor}")), "{cursor}");
    }
    assert!(dom.css().contains("cursor:ew-resize"));
}

#[test]
fn typed_jsx_controls_preserve_builder_behavior_and_node_properties() {
    use ffcrate::{Button, ButtonGroup, ButtonVariant, Field, view};

    let markup = view! {
        <Form action={20}>
            <Field key={1} action={11} label="Notes" multiline required value="Draft"/>
            <ButtonGroup>
                <Button key={2} action={12} label="Previous" enabled={false}/>
                <Button key={3} action={13} label="Next" leading={<Text text="→"/>}/>
            </ButtonGroup>
            <Button key={4} action={20} label="Save" variant={ButtonVariant::Primary}
                    semantic={Semantic::Submit} width={100.0} class="rounded-lg"/>
        </Form>
    };
    let builder = Node::form()
        .action(20)
        .child(
            Field::new(1, 11, "Notes")
                .multiline()
                .required(true)
                .value("Draft"),
        )
        .child(ButtonGroup::new([
            Button::new(2, 12, "Previous").enabled(false),
            Button::new(3, 13, "Next").leading(Node::label().text("→")),
        ]))
        .child(
            Node::from(Button::new(4, 20, "Save").variant(ButtonVariant::Primary))
                .semantic(Semantic::Submit)
                .width(100.0)
                .classes(classes!("rounded-lg")),
        );
    assert_eq!(Dom::new(&markup).snapshot(), Dom::new(&builder).snapshot());
}

#[test]
fn vectors_and_keyframes_render_real_svg_without_replacing_the_animated_node() {
    use ffcrate::{Motion, MotionPreset, Point, Size, Timing, Vector, VectorPath};
    let make = |revision| {
        Node::from(
            Vector::new(Size::new(40.0, 20.0))
                .paths([VectorPath::new([
                    Point::new(1.0, 2.0),
                    Point::new(39.0, 18.0),
                ])])
                .draw(Timing::new(400))
                .replay(revision),
        )
        .motion(Motion::preset(MotionPreset::FadeIn, Timing::new(200)).replay(revision))
        .key(44)
        .accessible_name("Trace")
    };
    let before = Dom::new(&make(0));
    let after = Dom::new(&make(1));
    let html = after.html();
    for mark in [
        "<svg",
        "viewBox=\"0 0 40 20\"",
        "<path",
        "pathLength=\"1\"",
        "aria-label=\"Trace\"",
    ] {
        assert!(html.contains(mark), "{mark}");
    }
    assert!(after.css().contains("@keyframes ff-stroke-"));
    assert!(after.css().contains("@keyframes ff-motion-"));
    assert!(after.css().contains("prefers-reduced-motion:reduce"));
    let patches = after.patches(&before);
    assert!(patches.contains("animation:ff-stroke-") && patches.contains("animation:ff-motion-"));
    assert!(!patches.contains("\"create\""));
}

#[test]
fn server_html_escapes_user_content_and_retains_editor_identity() {
    let node = Node::form()
        .action(30)
        .child(Node::heading(2).text("<test>&"))
        .child(Node::text_area().key(u64::MAX).text("\n\"</textarea><tag>"))
        .child(Node::link().href("javascript:alert(0)").text("unsafe"))
        .child(Node::pressable().semantic(Semantic::Submit).text("Submit"));
    let dom = Dom::new(&node);
    let html = dom.html();
    assert!(html.contains("<form") && html.contains("<h2"));
    assert!(html.contains("&lt;test&gt;&amp;") && html.contains("&lt;/textarea&gt;"));
    assert!(html.contains("data-ff-id=\"kffffffffffffffff\""));
    assert!(html.contains("type=\"submit\""));
    assert!(!html.contains("javascript:"));
    assert!(dom.snapshot().contains(r"\u003c/textarea\u003e"));
}

#[test]
fn successive_render_patches_update_text_without_replacing_an_input() {
    let view = |label| {
        Node::column()
            .theme(Theme::Light)
            .child(Node::input().key(5).action(9).text("draft"))
            .child(
                Node::label()
                    .key(10)
                    .text(label)
                    .classes(classes!("text-primary hover:text-sky-600")),
            )
    };
    let before = Dom::new(&view("before"));
    let after = Dom::new(&view("after"));
    assert_eq!(
        after.patches(&before),
        r#"{"patches":[["text","ka","after"]]}"#
    );
    assert!(after.css().contains(":hover"));
}

#[test]
fn a_portal_moves_between_parents_without_creating_its_editor_again() {
    use ffcrate::{GlobalId, Layer, Portal};
    let edit = || {
        Portal::new(
            GlobalId::new(72),
            Node::column().child(Node::input().text("draft")),
        )
    };
    let before = Dom::new(&Node::column().child(Node::column().key(8).child(edit())));
    let inline = Dom::new(&Node::column().child(Node::column().key(9).child(edit())));
    let floated = Dom::new(&Node::column().child(edit().layer(Layer::centered())));
    for (old, next) in [(&before, &inline), (&inline, &floated), (&floated, &before)] {
        let changes = next.patches(old);
        assert!(changes.contains(r#"["g48"]"#), "{changes}");
        assert!(!changes.contains(r#"["create","g48"#), "{changes}");
        assert!(!changes.contains(r#"["create","g48.0"#), "{changes}");
        assert!(next.html().contains(r#"data-ff-id="g48.0""#));
    }
}

#[test]
fn virtual_rows_mount_a_window_and_keep_table_and_field_semantics() {
    use ffcrate::{Checkbox, Field, InputKind};
    let root = Node::column()
        .child(
            Field::new(7, 41, "Period start")
                .kind(InputKind::Date)
                .error("Choose a date"),
        )
        .child(Checkbox::new(
            8,
            42,
            "Select all",
            ffcrate::CheckState::Mixed,
        ))
        .child(
            Node::column().semantic(Semantic::Table).child(
                Node::virtual_rows()
                    .key(9)
                    .semantic(Semantic::TableBody)
                    .height(40.0)
                    .row_height(20.0)
                    .overscan(0)
                    .children((0..100).map(|index| {
                        Node::label()
                            .semantic(Semantic::TableRow)
                            .text(format!("row:{index}"))
                    })),
            ),
        );
    let html = Dom::new(&root).html();
    assert!(
        html.contains(r#"for="ff-input-7""#) && html.contains(r#"aria-describedby="ff-help-7""#)
    );
    assert!(html.contains(r#"type="date""#) && html.contains(r#"aria-checked="mixed""#));
    assert!(
        html.contains(r#"role="rowgroup""#) && html.contains("row:1") && !html.contains("row:2")
    );
}

#[test]
fn a_theme_recolors_roles_but_preserves_brand_swatches_and_literal_colors() {
    let view = |theme| {
        Node::column().theme(theme).children([
            Node::pressable()
                .key(1)
                .classes(classes!("bg-accent"))
                .text("Action"),
            Node::column().key(2).classes(classes!("bg-steel-700")),
            Node::column()
                .key(3)
                .background(ColorRole::Accent.resolve(Theme::Dark)),
            Node::label().key(4).text("Default text"),
        ])
    };
    let light = Dom::new(&view(Theme::Light)).html();
    let dark = Dom::new(&view(Theme::Dark)).html();
    let property = |key: u32, name: &str, color: ffcrate::Color, html: &str| {
        let after_key = html
            .split_once(&format!("data-ff-id=\"k{key:x}\""))
            .unwrap()
            .1;
        let tag = after_key.split_once('>').unwrap().0;
        assert!(tag.contains(&format!(
            ";{name}:#{:02x}{:02x}{:02x}{:02x};",
            color.r, color.g, color.b, color.a
        )));
    };
    property(1, "background-color", Hue::Steel.color(700), &light);
    property(1, "background-color", Hue::Copper.color(300), &dark);
    for (theme, html) in [(Theme::Light, &light), (Theme::Dark, &dark)] {
        property(2, "background-color", Hue::Steel.color(700), html);
        property(3, "background-color", Hue::Copper.color(300), html);
        property(4, "color", theme.palette().text, html);
    }
}

#[test]
fn compat_classes_project_to_css_with_explicit_properties_and_width_bands() {
    use ffcrate::view;

    let tree = view! {
        <Grid class="grid-cols-3 grid-rows-2 @container light:bg-white dark:bg-black" theme={Theme::Light}>
            <View class="col-start-2 col-span-2 row-start-1 pt-2 ps-4 md:pt-3 max-md:pb-2 @sm:ps-6
                         w-4 sm:w-16 overflow-auto border-2 border-red-500 shadow-lg ring-4 ring-blue-500/50"
                  width={120.0}>
                <Image src="/logo.png" class="object-cover"/>
                <Button action={90} label="Save" class="items-center-safe hover:bg-accent focus:ring-2
                                                        active:bg-blue-500 pressed:opacity-50 disabled:opacity-0"/>
            </View>
        </Grid>
    };
    let dom = Dom::new(&tree);
    let html = format!("{}{}", dom.html(), dom.css());
    for token in [
        "grid-template-columns:repeat(3,minmax(0,1fr))",
        "grid-template-rows:repeat(2,minmax(0,1fr))",
        "grid-column:2 / span 2",
        "grid-row:1 / auto",
        "container-type:inline-size",
        "@container (width >= 384px)",
        "@media (width >= 768px)",
        "@media (width < 640px)",
        ":dir(rtl)",
        "overflow-x:auto",
        "object-fit:cover",
        "border-width:2px",
        "box-shadow:",
        "width:120px",
        "align-items:safe center",
        ":hover",
        ":focus",
        ":active",
    ] {
        assert!(html.contains(token), "Missing {token}");
    }
    assert!(!html.contains("width:64px"));
}
