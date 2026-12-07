use ffcrate::{
    Action, ActionKind, Gesture, GestureConfig, GestureRange, ImageFit, Model, Node, ProgressSize,
    View, WindowCommand,
    audio::{Control, Playback, PlaybackOptions, Player, PlayerStatus, Source},
    system::{Reply, Request, Status},
    view,
};

use crate::{
    NightSignal,
    artwork::{BORDER, COPPER, Glyph, INK, IconButton, PANEL, PAPER, SUBTLE, TILE, VIOLET},
    panel,
    tracks::{TRACKS, Track, adjacent, by_id},
};

const PLAY_MIX: u64 = 30;
const TOGGLE: u64 = 31;
const PREVIOUS: u64 = 32;
const NEXT: u64 = 33;
const SEEK: u64 = 34;
const REWIND: u64 = 35;
const ADVANCE: u64 = 36;
pub const POLL_PLAYHEAD: u64 = 90;
const CALLBACK_BASE: u64 = 90_000;
const PLAYER: Player = Player::new(1);

fn key(window: u64, field: &str) -> String {
    format!("signal:{window}:player:{field}")
}

fn number(model: &Model, window: u64, field: &str) -> u64 {
    model.get(&key(window, field)).parse().unwrap_or(0)
}

fn read<'a>(model: &'a Model, window: u64, field: &str) -> &'a str {
    model.get(&key(window, field))
}

fn put(model: &mut Model, window: u64, field: &str, value: impl Into<String>) {
    model.set(key(window, field), value);
}

fn active_track(model: &Model, window: u64) -> Option<&'static Track> {
    by_id(number(model, window, "track"))
}

fn running(model: &Model, window: u64) -> bool {
    matches!(read(model, window, "state"), "playing" | "loading")
}

// Every new intent invalidates replies from the previous source or transport command.
fn next_ticket(model: &mut Model, window: u64) -> u64 {
    let ticket = number(model, window, "ticket") + 1;
    put(model, window, "ticket", ticket.to_string());
    ticket
}

fn request(out: &mut Vec<WindowCommand>, command: Request) {
    out.push(WindowCommand::System(command));
}

// docs:open-audio
fn open(
    app: &NightSignal,
    model: &mut Model,
    window: u64,
    track: &Track,
    out: &mut Vec<WindowCommand>,
) {
    let Some(source) = Source::new(app.asset(track, "wav")) else {
        put(model, window, "state", "failed");
        return;
    };
    let ticket = next_ticket(model, window);
    put(model, window, "track", track.id.to_string());
    put(model, window, "scrub", "");
    put(model, window, "position", "0");
    put(
        model,
        window,
        "duration",
        (track.seconds * 1000).to_string(),
    );
    put(model, window, "state", "loading");
    request(
        out,
        PLAYER.open(
            CALLBACK_BASE + ticket * 2,
            &source,
            PlaybackOptions {
                autoplay: true,
                ..PlaybackOptions::default()
            },
        ),
    );
}
// docs:end

fn toggle(
    app: &NightSignal,
    model: &mut Model,
    window: u64,
    track: &Track,
    out: &mut Vec<WindowCommand>,
) {
    if active_track(model, window).map(|track| track.id) != Some(track.id)
        || matches!(read(model, window, "state"), "failed" | "ended")
    {
        open(app, model, window, track, out);
        return;
    }
    let ticket = next_ticket(model, window);
    let desired = if running(model, window) {
        Control::Pause
    } else {
        Control::Play
    };
    put(
        model,
        window,
        "state",
        if desired == Control::Play {
            "loading"
        } else {
            "paused"
        },
    );
    request(out, PLAYER.control(CALLBACK_BASE + ticket * 2, desired));
}

// docs:status
fn apply_status(model: &mut Model, window: u64, status: PlayerStatus) {
    let state = match status.playback {
        Playback::Loading => "loading",
        Playback::Ready | Playback::Paused => "paused",
        Playback::Playing => "playing",
        Playback::Ended => "ended",
        Playback::Failed => "failed",
    };
    put(model, window, "state", state);
    put(model, window, "position", status.position_ms.to_string());
    if let Some(duration) = status.duration_ms {
        put(model, window, "duration", duration.to_string());
    }
}
// docs:end

fn on_reply(app: &NightSignal, model: &mut Model, action: &Action, out: &mut Vec<WindowCommand>) {
    let window = action.window;
    let index = action.id - CALLBACK_BASE;
    let ticket = index / 2;
    if ticket != number(model, window, "ticket") {
        return;
    }
    let Some(reply) = Reply::decode(&action.value) else {
        return;
    };
    if reply.status != Status::Ready {
        put(model, window, "state", "failed");
        return;
    }
    if index.is_multiple_of(2) {
        request(out, PLAYER.status(action.id + 1));
    } else if let Some(status) = PlayerStatus::from_reply(&reply) {
        apply_status(model, window, status);
        if app.poll_on_native && running(model, window) {
            out.push(WindowCommand::RunTask(POLL_PLAYHEAD));
        }
    }
}

fn seek(model: &mut Model, window: u64, position: u64, out: &mut Vec<WindowCommand>) {
    put(model, window, "scrub", "");
    let deck = snapshot(model, window);
    if !deck.can_seek {
        return;
    }
    let position = position.min(deck.duration);
    let ticket = next_ticket(model, window);
    put(model, window, "position", position.to_string());
    request(
        out,
        PLAYER.control(CALLBACK_BASE + ticket * 2, Control::SeekMillis(position)),
    );
}

// docs:seek
fn scrub(model: &mut Model, action: &Action, out: &mut Vec<WindowCommand>) {
    let window = action.window;
    if action.kind == ActionKind::Cancel {
        put(model, window, "scrub", "");
        return;
    }
    let deck = snapshot(model, window);
    let Some(bounds) = action
        .target_bounds
        .filter(|bounds| bounds.width > 0.0 && deck.can_seek)
    else {
        return;
    };
    let fraction = ((action.position.x - bounds.x) / bounds.width).clamp(0.0, 1.0);
    let position = (fraction * deck.duration as f32).round() as u64;
    match action.kind {
        ActionKind::PanStart | ActionKind::PanMove => {
            put(model, window, "scrub", position.to_string())
        }
        ActionKind::Press | ActionKind::PanEnd => seek(model, window, position, out),
        _ => {}
    }
}
// docs:end

pub(crate) fn update(
    app: &NightSignal,
    model: &mut Model,
    action: &Action,
    out: &mut Vec<WindowCommand>,
) -> bool {
    let window = action.window;
    let track = active_track(model, window).unwrap_or(&TRACKS[0]);
    match (action.kind, action.id) {
        (ActionKind::ItemPress, PLAY_MIX) => {
            if let Some(track) = action.item.and_then(by_id) {
                toggle(app, model, window, track, out);
            }
        }
        (ActionKind::ItemPress, TOGGLE) => toggle(app, model, window, track, out),
        (ActionKind::ItemPress, id @ (PREVIOUS | NEXT)) => {
            let step = if id == NEXT { 1 } else { -1 };
            open(app, model, window, adjacent(track.id, step), out);
        }
        (_, SEEK) => scrub(model, action, out),
        (ActionKind::ItemPress, id @ (REWIND | ADVANCE)) => {
            let position = number(model, window, "position");
            seek(
                model,
                window,
                if id == REWIND {
                    position.saturating_sub(5000)
                } else {
                    position.saturating_add(5000)
                },
                out,
            );
        }
        (ActionKind::TaskSucceeded, POLL_PLAYHEAD) => {
            let ticket = number(model, window, "ticket");
            if running(model, window) {
                request(out, PLAYER.status(CALLBACK_BASE + ticket * 2 + 1));
            }
        }
        (ActionKind::System, id) if id >= CALLBACK_BASE => on_reply(app, model, action, out),
        _ => return false,
    }
    true
}

pub(crate) fn time(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub(crate) fn listen_button(model: &Model, window: u64, track: &Track, node: u64) -> Node {
    let pause = running(model, window)
        && active_track(model, window).map(|active| active.id) == Some(track.id);
    let name = if pause { "Pause mix" } else { "Listen now" };
    let icon = if pause { Glyph::Pause } else { Glyph::Play }.paint(INK);
    view! {
        <Pressable class="self-start justify-center rounded-full ripple" key={node} action={PLAY_MIX}
            action_item={track.id} accessible_name={name} height={42.0}
            padding_xy={(12.0, 0.0)} background={COPPER}>
            <Row class="items-center" gap={6.0}>
                {icon}
                <Text class="text-sm font-bold" text={name} color={INK} />
            </Row>
        </Pressable>
    }
}

pub(crate) struct Deck {
    pub(crate) track: &'static Track,
    pub(crate) position: u64,
    pub(crate) duration: u64,
    pub(crate) playing: bool,
    pub(crate) can_seek: bool,
    info: String,
}

pub(crate) fn snapshot(model: &Model, window: u64) -> Deck {
    let active = active_track(model, window);
    let track = active.unwrap_or(&TRACKS[0]);
    let position = read(model, window, "scrub")
        .parse()
        .unwrap_or_else(|_| number(model, window, "position"));
    let duration = if active.is_some() {
        number(model, window, "duration").max(1)
    } else {
        track.seconds * 1000
    };
    let state = read(model, window, "state");
    let info = match read(model, window, "state") {
        "failed" => "Can't play this mix".into(),
        "loading" => "Loading…".into(),
        _ if active.is_some() => format!("{} / {}", time(position / 1000), time(duration / 1000)),
        _ => "Ready to listen".into(),
    };
    Deck {
        track,
        info,
        position: position.min(duration),
        duration,
        playing: running(model, window),
        can_seek: active.is_some() && !matches!(state, "loading" | "failed"),
    }
}

pub(crate) fn timeline(deck: &Deck, key: u64) -> Node {
    let value = deck.position as f32 / deck.duration as f32;
    let horizontal = GestureConfig {
        pan_activation_x: Some(GestureRange::new(-3.0, 3.0)),
        pan_failure_y: Some(GestureRange::new(-20.0, 20.0)),
        max_pointers: 1,
        ..GestureConfig::default()
    };
    view! {
        <GestureDetector key={key} action={SEEK} enabled={deck.can_seek}
            gestures={Gesture::PAN | Gesture::TAP} gesture_config={horizontal} height={26.0}>
            <Stack height={26.0}>
                <View translate={(0.0, 11.0)}>
                    <Progress key={key + 1} size={ProgressSize::Small} label="Playback progress"
                        value={value} background={BORDER} fill_color={COPPER} />
                </View>
                <Row class="items-center" height={26.0}>
                    <Spacer flex={value} />
                    <View width={10.0} height={10.0} radius={5.0} background={PAPER} />
                    <Spacer flex={1.0 - value} />
                </Row>
            </Stack>
        </GestureDetector>
    }
}

pub(crate) fn transport(deck: &Deck, key: u64, large: bool, relative: bool) -> [Node; 3] {
    let (back, next) = if relative {
        (REWIND, ADVANCE)
    } else {
        (PREVIOUS, NEXT)
    };
    let diameter = if large { 48.0 } else { 37.0 };
    let small = |glyph| IconButton {
        glyph,
        diameter,
        ink: PAPER,
        fill: TILE,
    };
    let play = IconButton {
        glyph: if deck.playing {
            Glyph::Pause
        } else {
            Glyph::Play
        },
        diameter: if large { 58.0 } else { 41.0 },
        ink: INK,
        fill: VIOLET,
    };
    [
        small(if relative {
            Glyph::Rewind
        } else {
            Glyph::Previous
        })
        .render(
            key,
            back,
            0,
            if relative {
                "Back 5 seconds"
            } else {
                "Previous mix"
            },
        )
        .enabled(!relative || deck.can_seek),
        play.render(
            key + 1,
            TOGGLE,
            0,
            if deck.playing { "Pause" } else { "Play" },
        ),
        small(if relative {
            Glyph::Advance
        } else {
            Glyph::Next
        })
        .render(
            key + 2,
            next,
            0,
            if relative {
                "Forward 5 seconds"
            } else {
                "Next mix"
            },
        )
        .enabled(!relative || deck.can_seek),
    ]
}

pub(crate) fn relative_control(deck: &Deck, key: u64, rewind: bool) -> Node {
    let (action, name, text) = if rewind {
        (REWIND, "Back 5 seconds", "−5 s")
    } else {
        (ADVANCE, "Forward 5 seconds", "+5 s")
    };
    view! {
        <Pressable class="justify-center rounded-xl ripple" key={key} action={action} action_item={0}
            accessible_name={name} background={TILE} enabled={deck.can_seek} width={65.0} height={32.0}>
            <Text class="text-xs" text={text} color={PAPER} />
        </Pressable>
    }
}

// docs:deck
pub(crate) fn deck(app: &NightSignal, model: &Model, view: &View, wide: bool) -> Node {
    let deck = snapshot(model, view.window);
    let summary = view! {
        <Row class="items-center gap-2">
            <Image class="rounded-lg" src={app.asset(deck.track, "jpg")} width={35.0} height={35.0} fit={ImageFit::Cover} />
            <View class="flex-1" gap={2.0}>
                <Text class="text-sm font-bold" text={deck.track.title} color={PAPER} />
                <Text text={&deck.info} color={SUBTLE} font_size={11.0} />
            </View>
        </Row>
    };
    let rail = wide.then(|| view! { <View class="flex-1">{timeline(&deck, 500)}</View> });
    let controls = transport(&deck, 503, false, !wide);
    view! {
        <Row class="items-center" padding_xy={(10.0, 5.0)} gap={7.0}
            background={PANEL} border={BORDER} radius={if wide { 13.0 } else { 21.0 }}>
            {panel::open_control(summary, !wide)}
            {rail}
            <Row class="items-center" gap={5.0}>{controls}</Row>
        </Row>
    }
}
// docs:end
