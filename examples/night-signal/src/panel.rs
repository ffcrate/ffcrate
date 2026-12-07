use ffcrate::{
    Action, ActionKind, Align, Animate, Color, Easing, Gesture, GestureConfig, GesturePhase,
    GestureRange, LinearGradient, Model, Node, Semantic, Size, Transition, view,
};

use crate::{
    HOME, LIBRARY, Lesson, NightSignal,
    artwork::{BORDER, Glyph, INK, IconButton, PANEL, PAPER, SUBTLE, TILE, VIOLET, cover},
    playback::{self, Deck},
};

const OPEN: u64 = 38;
const CLOSE: u64 = 39;
const DRAG: u64 = 40;
const SETTLE_MS: u32 = 285;

fn field(window: u64, name: &str) -> String {
    format!("signal:{window}:panel:{name}")
}

fn is_open(model: &Model, window: u64) -> bool {
    model.get(&field(window, "open")) == "yes"
}

fn drag_offset(model: &Model, window: u64) -> Option<f32> {
    model
        .get(&field(window, "drag"))
        .parse::<f32>()
        .ok()
        .filter(|offset| offset.is_finite())
}

fn settle(model: &mut Model, window: u64, open: bool) {
    model.set(field(window, "open"), if open { "yes" } else { "" });
    model.set(field(window, "drag"), "");
}

// docs:panel-gesture
pub(crate) fn update(model: &mut Model, action: &Action) -> bool {
    let window = action.window;
    let open = is_open(model, window);
    match (action.id, action.kind) {
        (OPEN, ActionKind::Press | ActionKind::ItemPress) => settle(model, window, true),
        (CLOSE, ActionKind::Press | ActionKind::ItemPress) => settle(model, window, false),
        (DRAG, ActionKind::PanStart | ActionKind::PanMove) => {
            let offset = if open {
                action.delta.y.max(0.0)
            } else {
                action.delta.y.min(0.0)
            };
            model.set(field(window, "drag"), offset.to_string());
        }
        (DRAG, ActionKind::PanEnd) => {
            let direction = if open { 1.0 } else { -1.0 };
            let distance = action.delta.y * direction;
            let velocity = action
                .gesture
                .map_or(0.0, |event| event.velocity.y.clamp(-1600.0, 1600.0));
            let projected = distance + velocity * direction * 0.12;
            let threshold = if open {
                model.dimensions(window).map_or(108.0, |size| {
                    (size.content().height() * 0.16).clamp(72.0, 128.0)
                })
            } else {
                72.0
            };
            let change = distance >= 12.0 && projected >= threshold;
            settle(model, window, if change { !open } else { open });
        }
        (DRAG, ActionKind::Cancel) => settle(model, window, open),
        _ => return false,
    }
    true
}
// docs:end

fn vertical_drag(node: Node) -> Node {
    node.gesture_config(GestureConfig {
        pan_activation_y: Some(GestureRange::new(-7.0, 7.0)),
        pan_failure_x: Some(GestureRange::new(-28.0, 28.0)),
        max_pointers: 1,
        ..GestureConfig::default()
    })
    .on_gesture(Gesture::PAN, GesturePhase::Began, DRAG)
    .on_gesture(Gesture::PAN, GesturePhase::Changed, DRAG)
    .on_gesture(Gesture::PAN, GesturePhase::Ended, DRAG)
    .on_gesture(Gesture::PAN, GesturePhase::Cancelled, DRAG)
}

pub(crate) fn open_control(summary: Node, compact: bool) -> Node {
    let expand = Glyph::Up.paint(VIOLET);
    let button = view! {
        <Pressable class="flex-1 items-center gap-1 ripple" key={580} action={OPEN}
            accessible_name="Open player" height={44.0} radius={14.0}>
            {summary.flex(1.0)}
            {expand}
        </Pressable>
    };
    if compact {
        vertical_drag(button)
    } else {
        button
    }
}

pub(crate) fn bottom_navigation(route: &str, lesson: Lesson) -> Node {
    let tab = |key, action, name, glyph: Glyph, selected| {
        let tint = if selected { INK } else { SUBTLE };
        let background = if selected { VIOLET } else { PANEL };
        view! {
            <Pressable class="flex-1 justify-center ripple" key={key} action={action} action_item={0}
                accessible_name={name} height={46.0} radius={15.0}
                background={background} selected={selected}>
                <View class="items-center" gap={1.0}>
                    {glyph.paint(tint)}
                    <Text text={name} font_size={11.0} color={tint} bold={selected} />
                </View>
            </Pressable>
        }
    };
    let profile =
        (lesson == Lesson::Playback).then(|| tab(592, OPEN, "Now playing", Glyph::Play, false));
    view! {
        <Row gap={5.0} padding={4.0} radius={21.0} border={BORDER} background={PANEL}
            semantic={Semantic::Navigation} accessible_name="Listening room navigation">
            {tab(590, HOME, "Discover", Glyph::Discover, route == "discover")}
            {tab(591, LIBRARY, "Saved", Glyph::Save, route == "saved")}
            {profile}
        </Row>
    }
}

// docs:panel-layout
pub(crate) fn compose(
    app: &NightSignal,
    model: &Model,
    window: u64,
    size: Size,
    room: Node,
) -> Node {
    let open = is_open(model, window);
    let drag = drag_offset(model, window);
    let compact = size.width < 630.0;
    let width = if compact {
        size.width
    } else {
        (size.width * 0.55).clamp(345.0, 480.0)
    };
    let height = if compact {
        size.height
    } else {
        (size.height - 20.0).max(0.0)
    };
    let x = if compact {
        0.0
    } else if open {
        size.width - width - 10.0
    } else {
        size.width + 10.0
    };
    let y = if compact {
        ((if open { 0.0 } else { height }) + drag.unwrap_or(0.0)).clamp(0.0, height)
    } else {
        10.0
    };
    let duration = if drag.is_some() { 0 } else { SETTLE_MS };
    let movement = if compact {
        Animate::TranslateY
    } else {
        Animate::TranslateX
    };
    let shade = view! {
        <Pressable key={596} action={CLOSE} accessible_name="Close expanded player"
            width={size.width} height={size.height} background={Color::hex(0x08070c)}
            opacity={if open && !compact { 0.48 } else { 0.0 }} inert={!open || compact}
            transition={Transition::new(Animate::Opacity, SETTLE_MS)} />
    };
    let deck = playback::snapshot(model, window);
    let tint = if compact {
        match deck.track.slug {
            "glass" => Color::rgba(18, 38, 42, 199),
            "blue" => Color::rgba(26, 29, 51, 199),
            _ => Color::rgba(45, 28, 44, 199),
        }
    } else {
        Color::rgba(0, 0, 0, 0)
    };
    let player = view! {
        <View key={597} width={width} height={height} translate={(x, y)} pointer_boundary clip_children
            radius={if compact { (y / 5.0).min(20.0) } else { 20.0 }} inert={!open}
            backdrop_blur={if compact { 20.0 } else { 0.0 }} background={tint}
            transition={Transition::new(movement, duration).easing(Easing::EaseOut)}>
            {expanded(app, &deck, width, height, compact)}
        </View>
    };
    let player = if compact {
        vertical_drag(player)
    } else {
        player
    };
    view! {
        <Stack width={size.width} height={size.height} clip_children>
            {room.inert(open)}
            {shade}
            {player}
        </Stack>
    }
}
// docs:end

fn expanded(app: &NightSignal, deck: &Deck, width: f32, height: f32, compact: bool) -> Node {
    let drag_button = |button| {
        if compact {
            vertical_drag(button)
        } else {
            button
        }
    };
    let close = IconButton {
        glyph: if compact { Glyph::Down } else { Glyph::Back },
        diameter: 40.0,
        ink: PAPER,
        fill: TILE,
    }
    .render(600, CLOSE, 0, "Minimize player");
    let title = view! {
        <Row align={Align::Center} gap={12.0} height={44.0}>
            {drag_button(close)}
            <Text text="Now playing" bold={true} font_size={16.0} color={PAPER} />
            <Spacer flex={1.0} />
            <View width={30.0} height={4.0} radius={2.0} background={SUBTLE} />
        </Row>
    };
    let short = height < 495.0;
    let art_size = if short {
        (width * 0.27).clamp(55.0, 114.0)
    } else {
        (width - 48.0).min(height - 335.0).clamp(64.0, 405.0)
    };
    let position = playback::time(deck.position / 1000);
    let remaining = format!(
        "−{}",
        playback::time(deck.duration.saturating_sub(deck.position) / 1000)
    );
    let controls = playback::transport(deck, 610, true, false).map(drag_button);
    let shortcuts = [
        playback::relative_control(deck, 620, true),
        playback::relative_control(deck, 621, false),
    ]
    .map(drag_button);
    let cover = cover(app, deck.track, art_size, true)
        .width(art_size)
        .align_self(Align::Center);
    let caption = view! {
        <View gap={4.0}>
            <Heading level={1} text={deck.track.title} font_size={29.0} bold={true} color={PAPER} wrap={true} />
            <Text text={deck.track.artist} font_size={15.0} color={SUBTLE} wrap={true} />
        </View>
    };
    let mix = if short {
        view! { <Row align={Align::Center} gap={12.0}>{cover}{caption.flex(1.0)}</Row> }
    } else {
        view! { <View gap={8.0}>{cover}{caption}</View> }
    };
    let contents = view! {
        <View flex={1.0} padding_xy={(18.0, 12.0)} gap={7.0}
            semantic={Semantic::Section} accessible_name="Expanded player">
            {title}
            <Spacer flex={1.0} />
            {mix}
            <Spacer flex={1.0} />
            {playback::timeline(deck, 605)}
            <Row align={Align::Center}>
                <Text text={position} font_size={12.0} color={SUBTLE} />
                <Spacer flex={1.0} />
                <Text text={remaining} font_size={12.0} color={SUBTLE} />
            </Row>
            <Row class="items-center justify-center" gap={14.0}>{controls}</Row>
            <Row class="items-center justify-center gap-3">{shortcuts}</Row>
        </View>
    };
    if compact {
        contents
    } else {
        let theme = match deck.track.slug {
            "glass" => 0x234f51,
            "blue" => 0x30345a,
            _ => 0x613b48,
        };
        contents.gradient(LinearGradient::new([
            Color::hex(theme),
            Color::hex(0x171625),
            Color::hex(0x11101c),
        ]))
    }
}
