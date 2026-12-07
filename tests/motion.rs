use ffcrate::{
    AnimationOptions, AnimationOutcome, AnimationPhase, Canvas, Color, Easing, Entering, Event,
    Exiting, ImageFit, LayoutPreset, LayoutTransition, Node, NumberFormat, Point, PresenceMode,
    PresencePreset, Rect, Size, Ui, view,
};

#[derive(Default)]
struct Log {
    text: Vec<(String, Point, u8)>,
    strokes: Vec<Vec<Point>>,
    fills: Vec<(Rect, Color)>,
}

impl Canvas for Log {
    fn fill(&mut self, rect: Rect, tint: Color, _: f32) {
        self.fills.push((rect, tint));
    }
    fn text(&mut self, at: Point, text: &str, _: &str, _: f32, _: bool, color: Color) {
        self.text.push((text.into(), at, color.a));
    }
    fn measure_text(&mut self, text: &str, _: &str, _: f32, _: bool) -> f32 {
        text.chars().count() as f32 * 6.0
    }
    fn image(&mut self, _: Rect, _: &str, _: ImageFit) {}
    fn push_clip(&mut self, _: Rect) {}
    fn pop_clip(&mut self) {}
    fn stroke_path(&mut self, points: &[Point], _: f32, _: Color) {
        self.strokes.push(points.to_vec());
    }
}

fn draw(ui: &mut Ui, node: &Node) -> Log {
    let mut log = Log::default();
    ui.paint(node, Size::new(320.0, 120.0), &mut log);
    log
}

fn has_text(log: &Log, label: &str) -> bool {
    log.text.iter().any(|(text, _, _)| text == label)
}

#[test]
fn selection_slides_and_resizes_and_can_reverse_midway() {
    use ffcrate::{ColorRole, SegmentedOption, SegmentedRadioGroup, Tab, Tabs, TabsWidth, Theme};
    for scrollable_tabs in [false, true] {
        let tree = |selection| {
            let names = [(1, "Plan and actual"), (2, "Plan")];
            let strip = if scrollable_tabs {
                Node::from(
                    Tabs::new(
                        30,
                        31,
                        "View",
                        names.map(|(id, name)| {
                            Tab::new(100 + id, 200 + id, id, name, Node::column())
                        }),
                    )
                    .width(TabsWidth::Scroll)
                    .selected(selection),
                )
            } else {
                Node::from(
                    SegmentedRadioGroup::new(
                        30,
                        31,
                        "View",
                        names.map(|(id, name)| SegmentedOption::new(100 + id, id, name)),
                    )
                    .selected(selection),
                )
            };
            Node::column().child(strip)
        };
        let marker = |ui: &mut Ui, selection| {
            let draw = draw(ui, &tree(selection));
            let mut markers = draw
                .fills
                .iter()
                .filter(|(_, tint)| *tint == ColorRole::Selection.resolve(Theme::Dark));
            let result = markers.next().unwrap().0;
            assert!(markers.next().is_none());
            result
        };
        let mut ui = Ui::new();
        let initial = marker(&mut ui, 1);
        assert_eq!(marker(&mut ui, 2), initial);
        assert!(ui.event(Event::Tick(60)).redraw);
        let moving = marker(&mut ui, 2);
        assert!(moving.x > initial.x && moving.width < initial.width);
        assert_eq!(marker(&mut ui, 1), moving);
        ui.event(Event::Tick(300));
        assert_eq!(marker(&mut ui, 1), initial);
        ui.set_reduced_motion(true);
        let next = marker(&mut ui, 2);
        assert!(next.x > moving.x && next.width < moving.width);
        assert!(!ui.event(Event::Tick(320)).redraw);
    }
}

#[test]
fn toasts_at_the_top_put_the_newest_visible_entry_first() {
    use ffcrate::{
        GlobalId, ToastPosition, ToastViewport,
        notifications::{Toast, ToastQueue},
    };
    let mut queue = ToastQueue::new(3, 3);
    for (id, title) in ["First", "Second", "Third", "Waiting"]
        .into_iter()
        .enumerate()
    {
        queue.upsert(Toast::new(id as u64 + 1, title));
    }
    let mut ui = Ui::new();
    ui.set_reduced_motion(true);
    for (position, expected) in [
        (ToastPosition::BottomEnd, ["First", "Second", "Third"]),
        (ToastPosition::TopStart, ["Third", "Second", "First"]),
        (ToastPosition::TopCenter, ["Third", "Second", "First"]),
        (ToastPosition::TopEnd, ["Third", "Second", "First"]),
        (ToastPosition::BottomStart, ["First", "Second", "Third"]),
    ] {
        let viewport = ToastViewport::new(GlobalId::new(300), 301).position(position);
        let mut log = Log::default();
        ui.paint(
            &Node::column().child(viewport.render(&queue)),
            Size::new(640.0, 360.0),
            &mut log,
        );
        let labels: Vec<_> = log
            .text
            .iter()
            .filter(|(label, _, _)| {
                matches!(label.as_str(), "First" | "Second" | "Third" | "Waiting")
            })
            .collect();
        assert_eq!(
            labels
                .iter()
                .map(|(label, _, _)| label.as_str())
                .collect::<Vec<_>>(),
            expected
        );
        assert!(labels.windows(2).all(|pair| pair[0].1.y < pair[1].1.y));
    }
}

#[test]
fn bottom_toasts_reflow_in_place_when_a_sibling_enters_or_exits() {
    use ffcrate::{
        GlobalId, ToastViewport,
        notifications::{Toast, ToastDismissal, ToastLifetime, ToastQueue},
    };

    let page = |queue: &ToastQueue| {
        Node::column().child(ToastViewport::new(GlobalId::new(300), 301).render(queue))
    };
    let y = |ui: &mut Ui, node: &Node| {
        let mut log = Log::default();
        ui.paint(node, Size::new(430.0, 340.0), &mut log);
        log.text
            .iter()
            .find(|(label, _, _)| label == "First report")
            .unwrap()
            .1
            .y
    };
    let mut queue = ToastQueue::default();
    queue.upsert(Toast::new(1, "First report").lifetime(ToastLifetime::Persistent));
    let mut ui = Ui::new();
    ui.paint(&page(&queue), Size::new(430.0, 340.0), &mut Log::default());
    ui.event(Event::Tick(250));
    let original = y(&mut ui, &page(&queue));
    queue.upsert(Toast::new(2, "Second report").lifetime(ToastLifetime::Persistent));
    assert!((y(&mut ui, &page(&queue)) - original).abs() < 0.1);
    ui.event(Event::Tick(335));
    let moving = y(&mut ui, &page(&queue));
    ui.event(Event::Tick(470));
    let shifted = y(&mut ui, &page(&queue));
    assert!(shifted < moving && moving < original);

    queue.dismiss(2, ToastDismissal::Close);
    assert!((y(&mut ui, &page(&queue)) - shifted).abs() < 0.1);
    ui.event(Event::Tick(545));
    let returning = y(&mut ui, &page(&queue));
    assert!(shifted < returning && returning < original);
    ui.event(Event::Tick(705));
    assert!((y(&mut ui, &page(&queue)) - original).abs() < 0.1);
}

#[test]
fn wait_keeps_exit_visible_but_inert_and_starts_enter_once() {
    fn view_for(key: u64, name: &str) -> Node {
        view! {
            <Presence key={3} mode={PresenceMode::Wait} initial={false}>
                <Pressable key={key} action={key} width={180.0} height={34.0}
                    entering={Entering::preset(PresencePreset::Fade(None)).duration(200).on_finish(91)}
                    exiting={Exiting::preset(PresencePreset::Fade(None)).duration(200).on_finish(92)}>
                    <Text text={name}/>
                </Pressable>
            </Presence>
        }
    }
    let mut ui = Ui::new();
    let old = view_for(4, "Old screen");
    let new = view_for(5, "New screen");
    assert!(has_text(&draw(&mut ui, &old), "Old screen"));
    assert!(ui.focus_widget(4, false));
    let start = draw(&mut ui, &new);
    assert!(has_text(&start, "Old screen"));
    assert!(!has_text(&start, "New screen"));
    assert_eq!(ui.focused(), None);
    assert!(!ui.focus_widget(4, false));
    assert!(!ui.focus_widget(5, false));

    assert!(ui.event(Event::Tick(140)).redraw);
    let mid = draw(&mut ui, &new);
    assert!(
        mid.text
            .iter()
            .any(|(text, _, alpha)| text == "Old screen" && *alpha < 200)
    );
    assert!(!has_text(&mid, "New screen"));

    ui.event(Event::Tick(200));
    let finished_exit = draw(&mut ui, &new);
    assert!(!has_text(&finished_exit, "Old screen"));
    let tick = ui.event(Event::Tick(300));
    assert_eq!(tick.actions.len(), 1);
    assert_eq!(tick.actions[0].id, 92);
    assert_eq!(
        tick.actions[0].animation_outcome(),
        Some((AnimationPhase::Exiting, AnimationOutcome::Finished))
    );
    assert!(has_text(&draw(&mut ui, &new), "New screen"));
    assert!(ui.focus_widget(5, false));

    ui.event(Event::Tick(400));
    draw(&mut ui, &new);
    let events = ui.event(Event::Tick(401)).actions;
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].animation_outcome(),
        Some((AnimationPhase::Entering, AnimationOutcome::Finished))
    );
    draw(&mut ui, &new);
    assert!(ui.event(Event::Tick(500)).actions.is_empty());
}

#[test]
fn a_reappearing_key_uses_the_interrupted_pose_and_cancels_the_exit() {
    fn child() -> Node {
        Node::label()
            .key(12)
            .text("Report")
            .width(60.0)
            .height(30.0)
            .entering(
                Entering::preset(PresencePreset::Fade(None))
                    .duration(200)
                    .easing(Easing::Linear),
            )
            .exiting(
                Exiting::preset(PresencePreset::Fade(None))
                    .duration(200)
                    .easing(Easing::Linear)
                    .on_finish(90),
            )
    }
    let mut ui = Ui::new();
    let with_child = Node::view().child(child());
    let empty = Node::view();
    draw(&mut ui, &with_child);
    ui.event(Event::Tick(200));
    draw(&mut ui, &with_child);
    draw(&mut ui, &empty);
    ui.event(Event::Tick(300));
    let exiting = draw(&mut ui, &empty);
    let revived = draw(&mut ui, &with_child);
    assert_eq!(exiting.text, revived.text);
    let events = ui.event(Event::Tick(301)).actions;
    assert_eq!(
        events[0].animation_outcome(),
        Some((AnimationPhase::Exiting, AnimationOutcome::Cancelled))
    );
}

#[test]
fn a_second_reorder_starts_from_the_visible_rectangle() {
    fn ordered(reversed: bool) -> Node {
        let label = |key, text| {
            Node::label()
                .key(key)
                .width(80.0)
                .height(30.0)
                .text(text)
                .layout_transition(
                    LayoutTransition::new(LayoutPreset::Linear)
                        .duration(200)
                        .easing(Easing::Linear),
                )
        };
        Node::row().children(if reversed {
            [label(2, "Second"), label(1, "First")]
        } else {
            [label(1, "First"), label(2, "Second")]
        })
    }
    let position = |log: Log| {
        log.text
            .into_iter()
            .find(|(name, _, _)| name == "First")
            .unwrap()
            .1
            .x
    };
    let mut ui = Ui::new();
    assert_eq!(position(draw(&mut ui, &ordered(false))), 0.0);
    assert_eq!(position(draw(&mut ui, &ordered(true))), 0.0);
    ui.event(Event::Tick(100));
    let halfway = position(draw(&mut ui, &ordered(true)));
    assert_eq!(halfway, 40.0);
    assert_eq!(position(draw(&mut ui, &ordered(false))), halfway);
    ui.event(Event::Tick(300));
    assert_eq!(position(draw(&mut ui, &ordered(false))), 0.0);
}

#[test]
fn an_ancestor_resize_reflows_cards_without_starting_a_local_transition() {
    fn page(sidebar: f32, swapped: bool) -> Node {
        let item = |key, text| {
            Node::label()
                .key(key)
                .width(108.0)
                .height(26.0)
                .text(text)
                .layout_transition(
                    LayoutTransition::new(LayoutPreset::Linear)
                        .duration(200)
                        .easing(Easing::Linear)
                        .on_finish(93),
                )
        };
        let contents = Node::row()
            .gap(4.0)
            .flex_wrap(ffcrate::FlexWrap::Wrap)
            .height(66.0)
            .align_content(ffcrate::Distribution::Start)
            .children(if swapped {
                [item(42, "Second"), item(41, "First")]
            } else {
                [item(41, "First"), item(42, "Second")]
            });
        Node::row().child(Node::spacer().width(sidebar)).child(
            Node::view()
                .flex_basis(ffcrate::Basis::Pixels(0.0))
                .flex_grow(1.0)
                .child(contents),
        )
    }
    let at = |log: Log, label: &str| {
        log.text
            .into_iter()
            .find(|(name, _, _)| name == label)
            .unwrap()
            .1
    };
    let mut ui = Ui::new();
    assert_eq!(
        at(draw(&mut ui, &page(0.0, false)), "Second"),
        Point::new(112.0, 0.0)
    );
    assert_eq!(
        at(draw(&mut ui, &page(112.0, false)), "Second"),
        Point::new(112.0, 30.0)
    );
    assert!(!ui.event(Event::Tick(40)).redraw);
    assert_eq!(
        at(draw(&mut ui, &page(112.0, true)), "Second"),
        Point::new(112.0, 30.0)
    );
    assert!(ui.event(Event::Tick(140)).redraw);
    assert_eq!(at(draw(&mut ui, &page(112.0, true)), "Second").y, 15.0);
}

#[test]
fn disabling_exit_on_a_mounted_node_does_not_create_an_exit() {
    let child = Node::label()
        .key(14)
        .text("Report")
        .width(90.0)
        .height(30.0);
    let animated = Node::view().child(
        child
            .clone()
            .exiting(Exiting::preset(PresencePreset::Fade(None)).on_finish(98)),
    );
    let still_mounted = Node::view().child(child);
    let mut ui = Ui::new();
    assert!(has_text(&draw(&mut ui, &animated), "Report"));
    let log = draw(&mut ui, &still_mounted);
    assert_eq!(log.text.len(), 1);
    assert!(ui.event(Event::Tick(1000)).actions.is_empty());
}

#[test]
fn an_existing_motion_keeps_its_clock_while_its_parent_is_hidden() {
    use ffcrate::{Motion, MotionPreset, Timing};
    let child = Node::label()
        .key(15)
        .text("Report")
        .motion(Motion::preset(MotionPreset::FadeIn, Timing::new(100)));
    let hidden = Node::view().opacity(0.0).child(child.clone());
    let revealed = Node::view().child(child);
    let mut ui = Ui::new();
    assert!(draw(&mut ui, &hidden).text.is_empty());
    ui.event(Event::Tick(150));
    assert!(draw(&mut ui, &hidden).text.is_empty());
    let log = draw(&mut ui, &revealed);
    assert_eq!(log.text[0].0, "Report");
    assert_eq!(log.text[0].2, 255);
}

#[test]
fn number_and_ring_resume_from_the_current_value_and_obey_reduced_motion() {
    fn metrics(number: f64, fraction: f32, options: AnimationOptions) -> Node {
        view! {
            <View>
                <AnimatedNumber key={11} value={number} width={84.0} options={options}
                    format={NumberFormat::new(0).group(' ').suffix(" boxes")}/>
                <ProgressRing key={12} label="Production target" value={fraction} options={options}/>
            </View>
        }
    }
    let mut ui = Ui::new();
    let options = AnimationOptions::new(200).easing(Easing::Linear);
    let low = metrics(1_000.0, 0.25, options);
    let high = metrics(1_500.0, 0.75, options);
    let start = draw(&mut ui, &low);
    assert!(has_text(&start, "1 000 boxes"));
    assert_eq!(draw(&mut ui, &high).strokes, start.strokes);
    ui.event(Event::Tick(100));
    let mid = draw(&mut ui, &high);
    assert!(has_text(&mid, "1 250 boxes"));
    assert!(mid.strokes[1].len() > start.strokes[1].len());
    assert_eq!(draw(&mut ui, &low).text, mid.text);
    ui.set_reduced_motion(true);
    assert!(has_text(&draw(&mut ui, &low), "1 000 boxes"));
}

#[cfg(feature = "web")]
#[test]
fn projection_contains_svg_progress_and_typed_lifecycle_descriptors() {
    use ffcrate::web::Dom;
    use ffcrate::{Keyframe, Pose, ReduceMotion};
    let tree = view! {
        <Presence key={4} mode={PresenceMode::Wait} initial={false}>
            <View key={5}
                entering={Entering::keyframes(AnimationOptions::new(300).reduce_motion(ReduceMotion::Never), [
                    Keyframe::new(0.0).pose(Pose::IDENTITY.tilt(75.0, 0.0)),
                    Keyframe::new(1.0),
                ]).on_finish(987)}
                exiting={Exiting::preset(PresencePreset::Pinwheel)}
                layout_transition={LayoutTransition::new(LayoutPreset::Fading)}>
                <AnimatedNumber key={6} value={1_002.5} format={NumberFormat::new(1).decimal(',').group(' ')}/>
                <ProgressRing key={7} label="Output" value={0.72}/>
            </View>
        </Presence>
    };
    let dom = Dom::new(&tree);
    let html = dom.html();
    for token in [
        "data-ff-presence=\"wait\"",
        "data-ff-skip-initial",
        "data-ff-entering",
        "data-ff-exiting",
        "data-ff-layout-motion",
        "1 002,5",
        "<circle",
        "aria-valuenow=\"72.00\"",
        "aria-label=\"Output\"",
    ] {
        assert!(html.contains(token), "missing {token}");
    }
    assert!(dom.css().contains("prefers-reduced-motion"));
}
