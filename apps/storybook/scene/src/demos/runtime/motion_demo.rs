use ffcrate::{
    Action, ActionKind, Align, AnimatedNumber, AnimationOptions, AnimationOutcome, AnimationPhase,
    Axis, ColorRole, Easing, Entering, Exiting, FlipStyle, Keyframe, LayoutPreset,
    LayoutTransition, Model, Motion, MotionDirection, MotionPreset, Node, NumberFormat, Point,
    Presence, PresenceMode, PresencePreset, ProgressRing, Repeat, RotationCorner, SegmentedOption,
    SegmentedRadioGroup, Size, Spring, Timing, Vector, VectorPath, ZoomStyle, classes,
};

use crate::{button, card, catalog::StoryView, label};

include!(concat!(env!("OUT_DIR"), "/trace.rs"));

const REPLAY: u64 = 64_010;
const ALTERNATE: u64 = 64_011;
const COUNTER: u64 = 64_012;
const SHOW: u64 = 64_030;
const REPLACE: u64 = 64_031;
const WAIT: u64 = 64_032;
const DIRECTION: u64 = 64_033;
const USE_SPRING: u64 = 64_034;
const REORDER: u64 = 64_035;
const EXPAND: u64 = 64_036;
const METRIC: u64 = 64_037;
const BUSY: u64 = 64_038;
const FAMILY: u64 = 64_050;
const LAYOUT: u64 = 64_070;
const ENTER_DONE: u64 = 64_090;
const EXIT_DONE: u64 = 64_091;
const LAYOUT_DONE: u64 = 64_092;

const FAMILIES: [&str; 10] = [
    "Fade",
    "Bounce",
    "Flip",
    "LightSpeed",
    "Pinwheel",
    "Roll",
    "Rotate",
    "Slide",
    "Stretch",
    "Zoom",
];
const LAYOUTS: [&str; 6] = [
    "Linear",
    "Sequenced",
    "Fading",
    "Jumping",
    "Curved",
    "Entry/Exit",
];

fn state(window: u64, name: &str) -> String {
    format!("motion:{window}:{name}")
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let window = cx.view.window;
    let revision = cx.model.number(&state(window, "play")) as u64;
    let alternate = cx.model.get(&state(window, "alternate")) == "yes";
    let draw = if alternate {
        Timing::new(900).repeat(Repeat::Times(3)).alternate(true)
    } else {
        Timing::new(1_600)
    }
    .easing(Easing::EaseInOut);
    let trace = Vector::new(Size::new(210.0, 82.0))
        .paths(
            TRACE
                .iter()
                .map(|path| VectorPath::new(path.iter().map(|&[x, y]| Point::new(x, y)))),
        )
        .stroke(2.8)
        .draw(draw)
        .replay(revision);
    let samples = [
        ("Fade in", MotionPreset::FadeIn, ColorRole::Control),
        ("Slide up", MotionPreset::SlideUp, ColorRole::AccentSoft),
        ("Pulse", MotionPreset::Pulse, ColorRole::PositiveSoft),
        ("Shake", MotionPreset::Shake, ColorRole::Field),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (caption, preset, surface))| {
        Node::view()
            .key(64_020 + index as u64)
            .width(125.0)
            .padding(12.0)
            .background_role(surface)
            .radius(7.0)
            .motion(
                Motion::preset(preset, Timing::new(580).delay(index as u32 * 100)).replay(revision),
            )
            .child(label(caption, 14.0, ColorRole::Text).bold(true))
    });
    let custom = Motion::new(
        Timing::new(1_040).delay(180).easing(Easing::EaseInOut),
        [
            Keyframe::new(0.0).opacity(0.45).translate(-16.0, 0.0),
            Keyframe::new(0.55).translate(12.0, 0.0),
            Keyframe::new(1.0),
        ],
    )
    .replay(revision);
    vec![
        super::lottie_demo::story(cx),
        presence_story(cx),
        layout_story(cx),
        metrics_story(cx),
        card(
            "Component motion",
            "Replay the presets, then press the counter during a clip.",
            Node::view()
                .gap(12.0)
                .child(
                    Node::view()
                        .classes(classes!("flex-row flex-wrap gap-5"))
                        .children(samples),
                )
                .child(
                    Node::view()
                        .classes(classes!("flex-row flex-wrap gap-2"))
                        .child(button("Replay", REPLAY, true))
                        .child(
                            button(
                                &format!("Count {}", cx.model.number(&state(window, "count"))),
                                COUNTER,
                                false,
                            )
                            .motion(custom),
                        ),
                ),
        ),
        card(
            "Draw a vector outline",
            "The trace was compiled from an SVG path.",
            Node::view()
                .gap(10.0)
                .child(
                    Node::from(trace)
                        .key(64_027)
                        .width(284.0)
                        .height(110.0)
                        .color_role(ColorRole::Accent)
                        .background_role(ColorRole::Field)
                        .radius(8.0)
                        .accessible_name("Animated activity trace"),
                )
                .child(button(
                    if alternate {
                        "Play once"
                    } else {
                        "Play forward and reverse"
                    },
                    ALTERNATE,
                    false,
                )),
        ),
    ]
}

fn selection(name: &str, labels: &[&str], first: u64, active: usize) -> Node {
    Node::from(
        SegmentedRadioGroup::new(
            first,
            first,
            name,
            labels.iter().enumerate().map(|(i, caption)| {
                let id = first + i as u64;
                SegmentedOption::new(2000 + id, id, *caption)
            }),
        )
        .selected(first + active as u64),
    )
    .flex_wrap(ffcrate::FlexWrap::Wrap)
}

fn preset(family: usize, variant: usize) -> (PresencePreset, &'static str) {
    use MotionDirection::{Down, Left, Right, Up};
    let (direction, name) =
        [(Left, "left"), (Right, "right"), (Up, "up"), (Down, "down")][variant % 4];
    match family {
        0 | 1 => {
            let offset =
                (!variant.is_multiple_of(5)).then(|| [Left, Right, Up, Down][variant % 5 - 1]);
            let name = ["center", "left", "right", "up", "down"][variant % 5];
            let preset = if family == 0 {
                PresencePreset::Fade(offset)
            } else {
                PresencePreset::Bounce(offset)
            };
            (preset, name)
        }
        2 => {
            let variants = [
                (FlipStyle::Easy(Axis::Horizontal), "X"),
                (FlipStyle::Easy(Axis::Vertical), "Y"),
                (FlipStyle::Toward(Left), "left"),
                (FlipStyle::Toward(Right), "right"),
                (FlipStyle::Toward(Up), "up"),
                (FlipStyle::Toward(Down), "down"),
            ];
            let (style, name) = variants[variant % variants.len()];
            (PresencePreset::Flip(style), name)
        }
        3 => (PresencePreset::LightSpeed(direction), name),
        4 => (PresencePreset::Pinwheel, "center"),
        5 => (PresencePreset::Roll(direction), name),
        6 => {
            let variants = [
                (RotationCorner::DownLeft, "down left"),
                (RotationCorner::DownRight, "down right"),
                (RotationCorner::UpLeft, "up left"),
                (RotationCorner::UpRight, "up right"),
            ];
            let (corner, name) = variants[variant % variants.len()];
            (PresencePreset::Rotate(corner), name)
        }
        7 => (PresencePreset::Slide(direction), name),
        8 => {
            let (axis, name) = [(Axis::Horizontal, "X"), (Axis::Vertical, "Y")][variant % 2];
            (PresencePreset::Stretch(axis), name)
        }
        _ => {
            let variants = [
                (ZoomStyle::Center, "center"),
                (ZoomStyle::Rotate, "rotate"),
                (ZoomStyle::From(Left), "left"),
                (ZoomStyle::From(Right), "right"),
                (ZoomStyle::From(Up), "up"),
                (ZoomStyle::From(Down), "down"),
                (ZoomStyle::EasyUp, "easy up"),
                (ZoomStyle::EasyDown, "easy down"),
            ];
            let (style, name) = variants[variant % variants.len()];
            (PresencePreset::Zoom(style), name)
        }
    }
}

fn presence_story(cx: &StoryView<'_>) -> Node {
    let window = cx.view.window;
    let number = |name| cx.model.number(&state(window, name)) as usize;
    let visible = number("hidden") == 0;
    let revision = number("presence");
    let mode = if number("wait") == 0 {
        PresenceMode::Sync
    } else {
        PresenceMode::Wait
    };
    let family = number("family") % FAMILIES.len();
    let (effect, variant) = preset(family, number("variant"));
    let mut enter = Entering::preset(effect).duration(680).on_finish(ENTER_DONE);
    if number("spring") != 0 {
        enter = enter.spring(Spring::duration(850, 0.48));
    }
    let exit = Exiting::preset(effect).duration(520).on_finish(EXIT_DONE);
    let component = Node::view()
        .key(64_100 + (revision % 2) as u64)
        .width(222.0)
        .height(62.0)
        .justify_content(ffcrate::Distribution::Center)
        .padding_xy(14.0, 0.0)
        .radius(8.0)
        .background_role(if revision.is_multiple_of(2) {
            ColorRole::AccentSoft
        } else {
            ColorRole::PositiveSoft
        })
        .entering(enter)
        .exiting(exit)
        .child(
            label(
                if revision.is_multiple_of(2) {
                    "Project Atlas"
                } else {
                    "Project Nova"
                },
                16.0,
                ColorRole::Text,
            )
            .bold(true),
        );
    let children: Vec<_> = if visible { vec![component] } else { Vec::new() };
    let boundary = Node::from(
        Presence::with_children(64_104, children)
            .mode(mode)
            .initial(false),
    )
    .height(91.0)
    .width(280.0)
    .padding(12.0)
    .radius(9.0)
    .background_role(ColorRole::Field);
    let status = cx.model.get(&state(window, "presence-status"));
    card(
        "Presence and lifecycle",
        "Choose a preset, then replace the card to watch it leave and its replacement enter.",
        Node::view()
            .gap(12.0)
            .child(selection("Presence preset", &FAMILIES, FAMILY, family))
            .child(
                Node::view()
                    .classes(classes!("flex-row flex-wrap items-center gap-2"))
                    .child(button("Replace card", REPLACE, true))
                    .child(button(
                        if visible { "Hide card" } else { "Show card" },
                        SHOW,
                        false,
                    ))
                    .child(button(
                        if mode == PresenceMode::Wait {
                            "Mode · Wait"
                        } else {
                            "Mode · Sync"
                        },
                        WAIT,
                        false,
                    ))
                    .child(button(&format!("Variant · {variant}"), DIRECTION, false))
                    .child(button(
                        if number("spring") == 0 {
                            "Enter · Timing"
                        } else {
                            "Enter · Spring"
                        },
                        USE_SPRING,
                        false,
                    )),
            )
            .child(boundary)
            .child(label(
                if status.is_empty() { "Ready" } else { status },
                13.0,
                ColorRole::Secondary,
            )),
    )
}

fn layout_story(cx: &StoryView<'_>) -> Node {
    let window = cx.view.window;
    let active = cx.model.number(&state(window, "layout")) as usize % LAYOUTS.len();
    let preset = match active {
        0 => LayoutPreset::Linear,
        1 => LayoutPreset::Sequenced { reverse: false },
        2 => LayoutPreset::Fading,
        3 => LayoutPreset::Jumping { height: 22.0 },
        4 => LayoutPreset::Curved {
            x: Easing::EaseOut,
            y: Easing::EaseIn,
            width: Easing::QuadraticOut,
            height: Easing::SineInOut,
        },
        _ => LayoutPreset::EntryExit,
    };
    let transition = LayoutTransition::new(preset)
        .duration(720)
        .on_finish(LAYOUT_DONE);
    let transition = if active == 5 {
        transition
            .entering(Entering::preset(PresencePreset::Zoom(ZoomStyle::EasyDown)))
            .exiting(Exiting::preset(PresencePreset::Fade(Some(
                MotionDirection::Up,
            ))))
    } else {
        transition
    };
    let reverse = cx.model.number(&state(window, "order")) % 2 != 0;
    let expanded = cx.model.number(&state(window, "wide")) % 2 != 0;
    let order = if reverse { [2, 0, 1] } else { [0, 1, 2] };
    let names = ["Research", "Design", "Review"];
    let cards = order.into_iter().map(|index| {
        Node::view()
            .key(64_115 + index as u64)
            .layout_transition(transition.clone())
            .width(if index == 0 && expanded { 215.0 } else { 126.0 })
            .height(if index == 0 && expanded { 72.0 } else { 48.0 })
            .justify_content(ffcrate::Distribution::Center)
            .padding_xy(12.0, 0.0)
            .radius(8.0)
            .background_role(
                [
                    ColorRole::AccentSoft,
                    ColorRole::Field,
                    ColorRole::PositiveSoft,
                ][index],
            )
            .child(label(names[index], 14.0, ColorRole::Text).bold(true))
    });
    card(
        "Layout transitions",
        "Move and resize keyed cards. Press either control again during the transition to retarget it.",
        Node::view()
            .gap(12.0)
            .child(selection("Layout preset", &LAYOUTS, LAYOUT, active))
            .child(
                Node::view()
                    .classes(classes!("flex-row flex-wrap gap-2"))
                    .child(button("Reorder", REORDER, true))
                    .child(button("Toggle card size", EXPAND, false)),
            )
            .child(
                Node::view()
                    .classes(classes!("flex-row flex-wrap items-center gap-3"))
                    .height(120.0)
                    .children(cards),
            )
            .child(label(
                cx.model.get(&state(window, "layout-status")),
                13.0,
                ColorRole::Secondary,
            )),
    )
}

fn metrics_story(cx: &StoryView<'_>) -> Node {
    let window = cx.view.window;
    let high = cx.model.number(&state(window, "metric")) % 2 != 0;
    let busy = cx.model.number(&state(window, "busy")) % 2 != 0;
    let units = if high { 18_260.75 } else { 12_540.25 };
    let progress = if high { 0.82 } else { 0.31 };
    let options = AnimationOptions::new(820);
    let number = Node::from(
        AnimatedNumber::new(64_130, units)
            .options(options)
            .format(NumberFormat::new(2).group(' ').suffix(" points")),
    )
    .width(182.0)
    .font_size(26.0)
    .bold(true)
    .color_role(ColorRole::Text);
    let ring = ProgressRing::new(64_131)
        .size(60.0)
        .stroke(6.0)
        .options(options)
        .label("Target progress");
    let ring = if busy {
        ring.indeterminate()
    } else {
        ring.value(progress)
    };
    card(
        "Animated number and progress ring",
        "Update the target while a value is moving, or switch the ring to indeterminate progress.",
        Node::view()
            .gap(12.0)
            .child(
                Node::view()
                    .classes(classes!("flex-row flex-wrap items-center gap-4"))
                    .align(Align::Center)
                    .child(number)
                    .child(ring)
                    .child(label(
                        if busy {
                            "Measuring…"
                        } else if high {
                            "82% target"
                        } else {
                            "31% target"
                        },
                        13.0,
                        ColorRole::Secondary,
                    )),
            )
            .child(
                Node::view()
                    .classes(classes!("flex-row flex-wrap gap-2"))
                    .child(button("Update target", METRIC, true))
                    .child(button(
                        if busy { "Show value" } else { "Show busy ring" },
                        BUSY,
                        false,
                    )),
            ),
    )
}

pub(crate) fn update(model: &mut Model, action: &Action) -> bool {
    if super::lottie_demo::update(model, action) {
        return true;
    }
    let window = action.window;
    if let Some((phase, outcome)) = action.animation_outcome() {
        let (key, description) = match phase {
            AnimationPhase::Entering if action.id == ENTER_DONE => ("presence-status", "Enter"),
            AnimationPhase::Exiting if action.id == EXIT_DONE => ("presence-status", "Exit"),
            AnimationPhase::Layout if action.id == LAYOUT_DONE => {
                ("layout-status", "Layout transition")
            }
            _ => return false,
        };
        let result = if outcome == AnimationOutcome::Finished {
            "finished"
        } else {
            "interrupted"
        };
        model.set(state(window, key), format!("{description} {result}"));
        return true;
    }
    let id = match (action.kind, action.id, action.item) {
        (ActionKind::Press, id, _) | (ActionKind::ItemPress, FAMILY | LAYOUT, Some(id)) => id,
        _ => return false,
    };
    let advance = |model: &mut Model, name: &str| {
        let key = state(window, name);
        model.set(&key, (model.number(&key).wrapping_add(1)).to_string());
    };
    match id {
        REPLAY => advance(model, "play"),
        ALTERNATE => {
            let key = state(window, "alternate");
            let next = if model.get(&key) == "yes" {
                "no"
            } else {
                "yes"
            };
            model.set(key, next);
        }
        COUNTER => advance(model, "count"),
        SHOW => {
            let key = state(window, "hidden");
            model.set(&key, if model.number(&key) == 0 { "1" } else { "0" });
        }
        REPLACE => {
            advance(model, "presence");
            model.set(state(window, "hidden"), "0");
        }
        WAIT => {
            let key = state(window, "wait");
            model.set(&key, if model.number(&key) == 0 { "1" } else { "0" });
        }
        DIRECTION => advance(model, "variant"),
        USE_SPRING => {
            let key = state(window, "spring");
            model.set(&key, if model.number(&key) == 0 { "1" } else { "0" });
        }
        REORDER => advance(model, "order"),
        EXPAND => advance(model, "wide"),
        METRIC => advance(model, "metric"),
        BUSY => advance(model, "busy"),
        id if (FAMILY..FAMILY + FAMILIES.len() as u64).contains(&id) => {
            model.set(state(window, "family"), (id - FAMILY).to_string());
            model.set(state(window, "variant"), "0");
        }
        id if (LAYOUT..LAYOUT + LAYOUTS.len() as u64).contains(&id) => {
            model.set(state(window, "layout"), (id - LAYOUT).to_string());
        }
        _ => return false,
    }
    true
}
