//! Six checkpoints for the Night Signal quick start.

use ffcrate::{Action, ActionKind, Model, NavigationStack, Node, Scene, Size, View, WindowCommand};

mod artwork;
#[cfg(any(feature = "desktop", feature = "web"))]
pub mod assets;
mod browse;
mod panel;
mod playback;
mod tracks;

use tracks::{Mood, TRACKS, Track};

pub use playback::POLL_PLAYHEAD;

pub(crate) const FILTER: u64 = 20;
pub(crate) const HOME: u64 = 21;
pub(crate) const LIBRARY: u64 = 22;
pub(crate) const DETAIL: u64 = 23;
pub(crate) const BACK: u64 = 24;
pub(crate) const SAVE: u64 = 25;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lesson {
    FirstWindow,
    Components,
    Actions,
    Search,
    Navigation,
    Playback,
}

impl Lesson {
    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "first-window" => Some(Self::FirstWindow),
            "components" => Some(Self::Components),
            "actions" => Some(Self::Actions),
            "search" => Some(Self::Search),
            "navigation" => Some(Self::Navigation),
            "playback" => Some(Self::Playback),
            _ => None,
        }
    }
}

pub struct NightSignal {
    lesson: Lesson,
    assets: String,
    poll_on_native: bool,
}

impl NightSignal {
    pub fn new(lesson: Lesson, assets: impl Into<String>) -> Self {
        Self {
            lesson,
            assets: assets.into(),
            poll_on_native: false,
        }
    }

    pub fn poll_on_native(mut self) -> Self {
        self.poll_on_native = true;
        self
    }

    fn asset(&self, track: &Track, extension: &str) -> String {
        format!("{}/{}.{extension}", self.assets, track.slug)
    }
}

impl Scene for NightSignal {
    fn view(&self, model: &Model, view: &View) -> Node {
        let stack = stack(model, view.window);
        let screen = stack.current();
        let size = model
            .dimensions(view.window)
            .map(|size| Size::new(size.content().width(), size.content().height()))
            .unwrap_or(Size::new(760.0, 620.0));
        let wide = size.width >= 630.0;
        let page = stack.render(|entry| {
            if let Some(track) = detail_track(entry.route()) {
                browse::detail(self, track, model, view.window, wide)
            } else if entry.route() == "saved" {
                browse::library(self, model, view.window, wide)
            } else {
                browse::discover(self, model, view, entry.key(1), wide)
            }
        });
        let dock =
            (self.lesson == Lesson::Playback).then(|| playback::deck(self, model, view, wide));
        let room = artwork::shell(self.lesson, screen.route(), page, dock, wide);
        if self.lesson == Lesson::Playback {
            panel::compose(self, model, view.window, size, room)
        } else {
            room
        }
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        if self.lesson == Lesson::Playback
            && (panel::update(model, action) || playback::update(self, model, action, commands))
        {
            return;
        }
        let mut stack = stack(model, action.window);
        if self.lesson >= Lesson::Search
            && stack.current().route() == "discover"
            && browse::dispatch(model, action, commands, stack.current().key(1))
        {
            return;
        }
        if action.kind != ActionKind::ItemPress {
            return;
        }
        if self.lesson >= Lesson::Navigation && navigate(model, action, &mut stack) {
            return;
        }
        if self.lesson >= Lesson::Actions && action.id == FILTER {
            set_mood(model, action);
        }
    }
}

// docs:navigation
fn stack(model: &Model, window: u64) -> NavigationStack {
    NavigationStack::load(model, window, "night-signal", "discover")
}

fn navigate(model: &mut Model, action: &Action, stack: &mut NavigationStack) -> bool {
    match action.id {
        DETAIL => {
            if let Some(track) = action.item.and_then(tracks::by_id) {
                stack.push(model, format!("track/{}", track.slug));
            }
        }
        LIBRARY if stack.current().route() != "saved" => {
            stack.push(model, "saved");
        }
        HOME => {
            stack.pop_to_root(model);
        }
        BACK => {
            stack.pop(model);
        }
        SAVE => {
            if let Some(track) = action.item.and_then(tracks::by_id) {
                let key = saved_key(action.window, track);
                let next = if model.get(&key) == "yes" { "" } else { "yes" };
                model.set(key, next);
            }
        }
        _ => return false,
    }
    true
}
// docs:end

fn detail_track(route: &str) -> Option<&'static Track> {
    tracks::by_slug(route.strip_prefix("track/")?)
}

fn saved_key(window: u64, track: &Track) -> String {
    format!("signal:{window}:saved:{}", track.id)
}

fn is_saved(model: &Model, window: u64, track: &Track) -> bool {
    model.get(&saved_key(window, track)) == "yes"
}

// docs:filter
fn mood_key(window: u64) -> String {
    format!("signal:{window}:mood")
}

fn mood(model: &Model, window: u64) -> Option<Mood> {
    match model.get(&mood_key(window)) {
        "focus" => Some(Mood::Focus),
        "unwind" => Some(Mood::Unwind),
        _ => None,
    }
}

fn set_mood(model: &mut Model, action: &Action) {
    let value = match action.item {
        Some(1) => "focus",
        Some(2) => "unwind",
        _ => "",
    };
    model.set(mood_key(action.window), value);
}

fn matching_tracks(mood: Option<Mood>, query: &str) -> impl Iterator<Item = &'static Track> {
    let query = query.trim().to_ascii_lowercase();
    TRACKS.iter().filter(move |track| {
        mood.is_none_or(|value| track.mood == value)
            && (track.title.to_ascii_lowercase().contains(&query)
                || track.artist.to_ascii_lowercase().contains(&query))
    })
}
// docs:end
