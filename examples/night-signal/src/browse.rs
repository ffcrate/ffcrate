use ffcrate::{
    Action, ActionKind, Align, Direction, ImageFit, Model, Node, Semantic, View, WindowCommand,
    component, hooks::Scope, view,
};

use crate::{
    BACK, DETAIL, FILTER, Lesson, NightSignal, SAVE,
    artwork::{
        self, BORDER, COPPER, Glyph, INK, IconButton, PANEL, PAPER, SUBTLE, TILE, VIOLET, chip,
        cover, title,
    },
    is_saved, matching_tracks, mood, playback,
    tracks::{Mood, TRACKS, Track},
};

pub(crate) fn discover(
    app: &NightSignal,
    model: &Model,
    view: &View,
    key: u64,
    wide: bool,
) -> Node {
    let featured = hero(app, model, view.window, wide);
    if app.lesson == Lesson::FirstWindow {
        return featured;
    }
    let selected = mood(model, view.window);
    let library = if app.lesson >= Lesson::Search {
        Scope::render(model, view, key, |cx| {
            let (field, query) = search_field(cx);
            stations(app, selected, &query, Some(field), wide)
        })
    } else {
        stations(app, selected, "", None, wide)
    };
    view! { <View gap={15.0}>{featured}{library}</View> }
}

// docs:search
#[component]
fn search_field(cx: &mut Scope<'_>) -> (Node, String) {
    let query = use_state(String::new);
    let search = on(ActionKind::Change, |event| {
        query.set(event, event.action.value.clone());
    });
    let value = query.get().clone();
    let field = view! {
        <Input key={search} action={search} accessible_name="Search tracks"
            placeholder="Search tracks or artists" text={&value} background={PANEL}
            border={BORDER} color={PAPER} font_size={13.0} radius={10.0} />
    };
    (field, value)
}

pub(crate) fn dispatch(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
    key: u64,
) -> bool {
    Scope::dispatch(model, action, commands, key, |cx| search_field(cx).0)
}
// docs:end

// docs:featured
fn hero(app: &NightSignal, model: &Model, window: u64, wide: bool) -> Node {
    let track = &TRACKS[0];
    let action = match app.lesson {
        Lesson::Playback => Some(playback::listen_button(model, window, track, 410)),
        Lesson::Navigation => Some(view! {
            <Pressable class="self-start justify-center rounded-xl ripple" key={410}
                action={DETAIL} action_item={track.id} accessible_name="View featured mix"
                height={42.0} padding_xy={(13.0, 0.0)} background={COPPER}>
                <Text class="text-sm font-bold" text="View featured mix" color={INK} />
            </Pressable>
        }),
        _ => None,
    };
    let copy = view! {
        <View class="gap-2" flex={if wide { 1.0 } else { 0.0 }}>
            <Text text="FEATURED MIX" font_size={11.0} color={COPPER} bold={true} />
            <Heading level={1} text={track.title} font_size={if wide { 38.0 } else { 29.0 }}
                color={PAPER} bold={true} wrap={true} />
            <Text class="text-sm" text={track.description} color={PAPER} wrap />
            {action}
        </View>
    };
    let image = cover(app, track, if wide { 166.0 } else { 118.0 }, true);
    let content = if wide {
        [copy, view! { <View flex={1.08}>{image}</View> }]
    } else {
        [image, copy]
    };
    view! {
        <View direction={artwork::axis(wide)} gap={if wide { 17.0 } else { 12.0 }}
            padding={if wide { 17.0 } else { 13.0 }} radius={17.0} gradient={artwork::wash()}>
            {content}
        </View>
    }
}
// docs:end

fn stations(
    app: &NightSignal,
    selected: Option<Mood>,
    query: &str,
    field: Option<Node>,
    wide: bool,
) -> Node {
    let tracks: Vec<_> = matching_tracks(selected, query).collect();
    let count = format!(
        "{} {}",
        tracks.len(),
        if tracks.len() == 1 { "mix" } else { "mixes" }
    );
    let toolbar = (app.lesson >= Lesson::Actions).then(|| {
        let filters = view! {
            <Row gap={6.0}>
                {chip(230, FILTER, 0, "All", selected.is_none())}
                {chip(231, FILTER, 1, "Focus", selected == Some(Mood::Focus))}
                {chip(232, FILTER, 2, "Unwind", selected == Some(Mood::Unwind))}
            </Row>
        };
        if wide {
            let search = field.map(|input| view! { <View class="flex-1">{input}</View> });
            view! { <Row class="items-center" gap={10.0}>{filters}{search}</Row> }
        } else {
            view! { <View class="gap-2">{filters}{field}</View> }
        }
    });
    let results = if tracks.is_empty() {
        empty("No matching mixes", "Try another title or mood.")
    } else {
        cards(app, tracks, wide)
    };
    view! {
        <View gap={10.0}>
            <Row class="items-center gap-2">
                {title(2, "Browse mixes", 23.0)}
                <Spacer flex={1.0} />
                <Text text={count} font_size={12.0} color={SUBTLE} />
            </Row>
            {toolbar}
            {results}
        </View>
    }
}

fn cards(app: &NightSignal, tracks: Vec<&Track>, wide: bool) -> Node {
    let cards: Vec<_> = tracks
        .into_iter()
        .map(|track| card(app, track, wide))
        .collect();
    if wide {
        view! { <Grid columns={[ffcrate::Track::Fr(1.0); 3]} gap={10.0} semantic={Semantic::List}>{cards}</Grid> }
    } else {
        view! { <View class="gap-2" semantic={Semantic::List}>{cards}</View> }
    }
}

// docs:track-card
fn card(app: &NightSignal, track: &Track, wide: bool) -> Node {
    let key = 300 + track.id;
    let art = if wide {
        cover(app, track, 80.0, false)
    } else {
        view! { <Image class="rounded-xl" width={49.0} height={49.0}
        src={app.asset(track, "jpg")} fit={ImageFit::Cover} /> }
    };
    let artist = format!("{} · {}", track.artist, track.mood.label());
    let arrow = (app.lesson >= Lesson::Navigation).then(|| Glyph::Open.paint(SUBTLE));
    let metadata = view! {
        <Row class="items-center gap-1" flex={if wide { 0.0 } else { 1.0 }}>
            <View class="flex-1" gap={3.0}>
                <Text class="font-bold" text={track.title} font_size={15.0} color={PAPER} />
                <Text class="text-xs" text={artist} color={SUBTLE} />
            </View>
            {arrow}
        </Row>
    };
    let direction = if wide {
        Direction::Column
    } else {
        Direction::Row
    };
    let align = if wide { Align::Stretch } else { Align::Center };
    if app.lesson >= Lesson::Navigation {
        view! {
            <Pressable class="p-2 gap-2 justify-center ripple" key={key} action={DETAIL}
                action_item={track.id} accessible_name={format!("Open {}", track.title)}
                direction={direction} align={align} background={TILE} radius={11.0}>
                {art}
                {metadata}
            </Pressable>
        }
    } else {
        view! {
            <View class="p-2 gap-2" key={key} semantic={Semantic::ListItem}
                direction={direction} align={align} background={TILE} radius={11.0}>
                {art}
                {metadata}
            </View>
        }
    }
}
// docs:end

pub(crate) fn library(app: &NightSignal, model: &Model, window: u64, wide: bool) -> Node {
    let tracks: Vec<_> = TRACKS
        .iter()
        .filter(|track| is_saved(model, window, track))
        .collect();
    view! {
        <View gap={12.0}>
            {title(1, "Saved mixes", 31.0)}
            {if tracks.is_empty() {
            empty(
                "Nothing saved yet",
                "Open a mix and use Save to add it here.",
            )
        } else {
            cards(app, tracks, wide)
            }}
        </View>
    }
}

pub(crate) fn detail(
    app: &NightSignal,
    track: &Track,
    model: &Model,
    window: u64,
    wide: bool,
) -> Node {
    let saved = is_saved(model, window, track);
    let back = IconButton {
        glyph: Glyph::Back,
        diameter: 40.0,
        ink: PAPER,
        fill: PANEL,
    }
    .render(402, BACK, 0, "Go back");
    let save_name = if saved {
        "Remove from saved"
    } else {
        "Save mix"
    };
    let listen = (app.lesson == Lesson::Playback)
        .then(|| playback::listen_button(model, window, track, 404));
    let credit = format!("{} · {}", track.artist, playback::time(track.seconds));
    let info = view! {
        <View gap={9.0}>
            <Text text={track.mood.label()} font_size={13.0} color={COPPER} bold={true} />
            {title(1, track.title, if wide { 36.0 } else { 30.0 }).wrap(true)}
            <Text text={credit} font_size={14.0} color={SUBTLE} />
            <Text text={track.description} font_size={15.0} color={PAPER} wrap={true} />
            <Row class="items-center gap-2">
                {listen}
                <Pressable class="justify-center rounded-xl ripple" key={403} action={SAVE}
                    action_item={track.id} accessible_name={save_name} height={42.0}
                    padding_xy={(12.0, 0.0)} gap={6.0} background={PANEL} selected={saved}>
                    {if saved { Glyph::Saved } else { Glyph::Save }.paint(VIOLET)}
                    <Text class="text-sm" text={if saved { "Saved" } else { "Save" }} color={PAPER} />
                </Pressable>
            </Row>
        </View>
    };
    let image = cover(app, track, if wide { 231.0 } else { 160.0 }, true);
    let parts = if wide {
        [image.flex(1.0), info.flex(1.0)]
    } else {
        [image, info]
    };
    view! {
        <View gap={10.0}>
            <Row gap={9.0} align={Align::Center}>{back}<Text text="Back" font_size={14.0} color={SUBTLE} /></Row>
            <View direction={artwork::axis(wide)} padding={14.0} gap={16.0}
                gradient={artwork::wash()} radius={15.0}>
                {parts}
            </View>
        </View>
    }
}

fn empty(heading: &str, detail: &str) -> Node {
    view! {
        <View gap={4.0} padding={14.0} background={TILE} radius={11.0}>
            {title(3, heading, 17.0)}
            <Text text={detail} font_size={14.0} color={SUBTLE} wrap={true} />
        </View>
    }
}
