use ffcrate::{
    Action, ActionKind, Align, ColorRole, DeviceOrientation, Dimensions, Distribution, Edges,
    Extent, Gesture, GestureConfig, GesturePhase, GestureRange, GlobalId, ImageFit, Insets,
    MediaKind, MediaPanel, MediaPosition, Model, Node, Orientation, Rotation, ScreenOrientation,
    ScrollEdgeFade, ViewportSample, ViewportSnapshot, classes,
};

use crate::{
    button, caption,
    catalog::{Platform, StoryView},
    field, label, title,
};

const FLOATING: u64 = 64_110;
const BOTTOM: u64 = 64_111;
const CONFERENCE: u64 = 64_112;
const HIDE: u64 = 64_113;
const MINI: u64 = 64_114;
const MID: u64 = 64_115;
const FULL: u64 = 64_116;
const TILT: u64 = 64_117;
const TURN: u64 = 64_118;
const PLAY: u64 = 64_119;
const NOTE: u64 = 64_120;
const DRAG: u64 = 64_121;
const PLAYER: GlobalId = GlobalId::new(64_122);
const HOST: u64 = 64_126;

fn state(window: u64, name: &str) -> String {
    format!("media-panel:{window}:{name}")
}

fn simulation(window: u64) -> u64 {
    window ^ (1 << 63)
}

fn kind(model: &Model, window: u64) -> MediaKind {
    match model.get(&state(window, "kind")) {
        "bottom" => MediaKind::Bottom,
        "conference" => MediaKind::Conference,
        _ => MediaKind::Floating,
    }
}

fn position(model: &Model, window: u64) -> MediaPosition {
    match model.get(&state(window, "position")) {
        "hidden" => MediaPosition::Hidden,
        "mid" => MediaPosition::Mid,
        "full" => MediaPosition::Fullscreen,
        _ => MediaPosition::Mini,
    }
}

fn store_position(model: &mut Model, window: u64, position: MediaPosition) {
    model.set(
        state(window, "position"),
        match position {
            MediaPosition::Hidden => "hidden",
            MediaPosition::Mini => "mini",
            MediaPosition::Mid => "mid",
            MediaPosition::Fullscreen => "full",
        },
    );
}

fn media(model: &Model, window: u64) -> MediaPanel {
    MediaPanel::new(PLAYER, kind(model, window), position(model, window))
        .fullscreen_on_rotation(true)
}

fn simulated_pose(landscape: bool) -> DeviceOrientation {
    if landscape {
        DeviceOrientation::LandscapeLeft
    } else {
        DeviceOrientation::PortraitUp
    }
}

fn sample(landscape: bool, device: DeviceOrientation) -> ViewportSample {
    let (screen, safe, orientation, rotation) = if landscape {
        (
            Extent::new(620.0, 352.0),
            Insets::new(10.0, 17.0, 9.0, 17.0),
            ScreenOrientation::Landscape,
            Rotation::Right,
        )
    } else {
        (
            Extent::new(368.0, 480.0),
            Insets::new(20.0, 0.0, 16.0, 0.0),
            ScreenOrientation::Portrait,
            Rotation::Zero,
        )
    };
    ViewportSample::new(
        Dimensions::new(screen, 2.0)
            .with_screen(screen)
            .with_safe_area_metrics(ffcrate::SafeArea::from_window(safe)),
        Orientation {
            device,
            screen: orientation,
            rotation: Some(rotation),
        },
    )
    .rotates_with_display(true)
}

fn snapshot(model: &Model, window: u64) -> ViewportSnapshot {
    model.viewport(simulation(window)).unwrap_or_else(|| {
        let first = sample(false, simulated_pose(false));
        ViewportSnapshot {
            revision: 0,
            dimensions: first.dimensions,
            orientation: first.orientation,
        }
    })
}

fn host_mode(model: &Model, window: u64) -> bool {
    match model.get(&state(window, "source")) {
        "host" => true,
        "simulation" => false,
        _ => model.get("storybook.platform") == "mobile",
    }
}

fn player_viewport(model: &Model, window: u64) -> ViewportSnapshot {
    if host_mode(model, window)
        && let Some(observed) = model.viewport(window)
    {
        observed
    } else {
        snapshot(model, window)
    }
}

fn dimensions(cx: &StoryView<'_>, viewport: ViewportSnapshot) -> ViewportSnapshot {
    let window = viewport.dimensions.window();
    let available = cx
        .model
        .dimensions(cx.view.window)
        .map(|dimensions| {
            let margin = match cx.platform {
                Platform::Web => 90.0,
                Platform::Mobile => 36.0,
                Platform::Desktop => 315.0,
            };
            (dimensions.root().width() - margin).max(165.0)
        })
        .unwrap_or(window.width());
    let width = available.min(window.width()).min(620.0);
    let height = if viewport.orientation.screen == ScreenOrientation::Landscape {
        (window.height() * width / window.width()).max(190.0)
    } else {
        window.height().min(480.0)
    };
    ViewportSnapshot {
        dimensions: viewport.dimensions.with_root(Extent::new(width, height)),
        ..viewport
    }
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let window = cx.view.window;
    let kind = kind(cx.model, window);
    let drag = cx.model.get(&state(window, "drag")).parse().ok();
    let media = media(cx.model, window).drag_offset(drag);
    let host_mode = host_mode(cx.model, window);
    let viewport = dimensions(cx, player_viewport(cx.model, window));
    let layout = media.layout_viewport(viewport);
    let playing = cx.model.get(&state(window, "playing")) == "yes";
    let modes = Node::view()
        .classes(classes!("flex-row flex-wrap gap-2"))
        .child(button("Floating", FLOATING, kind == MediaKind::Floating))
        .child(button("Bottom", BOTTOM, kind == MediaKind::Bottom))
        .child(button(
            "Conference",
            CONFERENCE,
            kind == MediaKind::Conference,
        ));
    let controls = Node::view()
        .classes(classes!("flex-row flex-wrap gap-2"))
        .child(button(
            "Hide",
            HIDE,
            layout.position == MediaPosition::Hidden,
        ))
        .child(button("Mini", MINI, layout.position == MediaPosition::Mini))
        .child(button("Mid", MID, layout.position == MediaPosition::Mid))
        .child(button(
            "Fullscreen",
            FULL,
            layout.position == MediaPosition::Fullscreen,
        ))
        .child(button("Tilt device only", TILT, false))
        .child(button("Rotate display", TURN, false))
        .child(button(
            if host_mode {
                "Use simulation"
            } else {
                "Use host"
            },
            HOST,
            false,
        ));
    let notes_header = Node::column()
        .padding_edges(Edges {
            top: 11.0,
            right: 11.0,
            bottom: 0.0,
            left: 11.0,
        })
        .gap(8.0)
        .child(title("Run notes", 18.0))
        .child(caption(format!(
            "Available app area · {:.0} × {:.0} pt",
            layout.application.width, layout.application.height
        )))
        .child(
            field(
                cx.model.get(&state(window, "note")),
                "Draft a note for the reviewer",
                NOTE,
                NOTE,
                false,
            )
            .height(37.0),
        );
    let app = Node::view()
        .background_role(ColorRole::Surface)
        .child(notes_header)
        .child(
            Node::scroll_view()
                .key(64_123)
                .flex(1.0)
                .gap(5.0)
                .content_padding(Edges {
                    top: 8.0,
                    right: 11.0,
                    bottom: 11.0,
                    left: 11.0,
                })
                .scroll_edge_fade(ScrollEdgeFade::new(13.0).color_role(ColorRole::Surface))
                .children((1..18).map(|row| {
                    label(
                        format!("Task {row:02} · Review queued"),
                        12.0,
                        ColorRole::Secondary,
                    )
                    .height(23.0)
                })),
        );
    let grip = Node::view()
        .key(64_124)
        .width(106.0)
        .height(38.0)
        .padding_xy(7.0, 10.0)
        .radius(6.0)
        .background_role(ColorRole::Control)
        .gesture_config(GestureConfig {
            pan_activation_y: Some(GestureRange::new(-8.0, 8.0)),
            pan_failure_x: Some(GestureRange::new(-20.0, 20.0)),
            max_pointers: 1,
            ..Default::default()
        })
        .on_gesture(Gesture::PAN, GesturePhase::Began, DRAG)
        .on_gesture(Gesture::PAN, GesturePhase::Changed, DRAG)
        .on_gesture(Gesture::PAN, GesturePhase::Ended, DRAG)
        .on_gesture(Gesture::PAN, GesturePhase::Cancelled, DRAG)
        .child(
            Node::row()
                .align(Align::Center)
                .gap(5.0)
                .child(label("Drag", 13.0, ColorRole::Text).bold(true))
                .child(ffcrate::BuiltinIcon::ArrowsVertical),
        );
    let overlay = Node::view()
        .padding(6.0)
        .justify_content(if kind == MediaKind::Floating {
            Distribution::End
        } else {
            Distribution::Start
        })
        .child(
            Node::view()
                .classes(classes!("flex-row gap-2"))
                .align_items(Align::Center)
                .child(Node::spacer().flex(1.0))
                .child(button(if playing { "Pause" } else { "Play" }, PLAY, false))
                .child(grip),
        );
    let video_preview = Node::picture()
        .key(64_125)
        .src(cx.model.get("image"))
        .fit(ImageFit::Cover);
    let host = cx.model.viewport(window).map(|host| {
        let root = host.dimensions.root();
        format!(
            "Host · {:.0} × {:.0} pt · {:?} screen · {:?} device",
            root.width(),
            root.height(),
            host.orientation.screen,
            host.orientation.device
        )
    });
    let orientation = viewport.orientation;
    let metrics = format!(
        "{} #{} · {:?} screen · {:?} device · {:?}",
        if host_mode { "Window" } else { "Preview" },
        viewport.revision,
        orientation.screen,
        orientation.device,
        layout.position
    );
    let preview = media
        .render_with_controls(layout, app, video_preview, overlay)
        .radius(10.0)
        .background_role(ColorRole::Control)
        .border_role(ColorRole::Border);
    let mut view = vec![modes, controls, caption(metrics), preview];
    view.extend(host.map(caption));
    view
}

pub(crate) fn update(model: &mut Model, action: &Action) -> bool {
    let window = action.window;
    match action.id {
        NOTE if action.kind == ActionKind::Change => {
            model.set(state(window, "note"), &action.value)
        }
        DRAG => {
            let Some(gesture) = action.gesture else {
                return false;
            };
            let drag = state(window, "drag");
            match gesture.phase {
                GesturePhase::Began | GesturePhase::Changed => {
                    model.set(drag, gesture.translation.y.to_string())
                }
                GesturePhase::Cancelled => model.set(drag, ""),
                GesturePhase::Ended => {
                    model.set(drag, "");
                    let panel = media(model, window);
                    let layout = panel.layout_viewport(player_viewport(model, window));
                    store_position(
                        model,
                        window,
                        panel.after_drag(layout, gesture.translation.y, gesture.velocity.y),
                    );
                }
            }
        }
        FLOATING => model.set(state(window, "kind"), "floating"),
        BOTTOM => model.set(state(window, "kind"), "bottom"),
        CONFERENCE => model.set(state(window, "kind"), "conference"),
        HIDE => store_position(model, window, MediaPosition::Hidden),
        MINI => store_position(model, window, MediaPosition::Mini),
        MID => store_position(model, window, MediaPosition::Mid),
        FULL => store_position(model, window, MediaPosition::Fullscreen),
        HOST => {
            let source = if host_mode(model, window) {
                "simulation"
            } else {
                "host"
            };
            model.set(state(window, "source"), source);
        }
        TILT | TURN => {
            model.set(state(window, "drag"), "");
            model.set(state(window, "source"), "simulation");
            let orientation = snapshot(model, window).orientation;
            let landscape = orientation.screen == ScreenOrientation::Landscape;
            let (landscape, pose) = if action.id == TURN {
                (!landscape, simulated_pose(!landscape))
            } else {
                (
                    landscape,
                    simulated_pose(orientation.device.landscape() != Some(true)),
                )
            };
            model.publish_viewport(simulation(window), sample(landscape, pose));
        }
        PLAY => {
            let key = state(window, "playing");
            model.set(
                &key,
                if model.get(&key) == "yes" {
                    "no"
                } else {
                    "yes"
                },
            );
        }
        _ => return false,
    }
    true
}
