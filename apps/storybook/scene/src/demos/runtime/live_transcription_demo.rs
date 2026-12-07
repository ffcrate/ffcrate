use crate::{button, caption, card, catalog::StoryView};
use ffcrate::{
    Action, ActionKind, Model, Node, Select, SelectOption, SelectState, Semantic, WindowCommand,
    live_transcription::{
        self as live, DemoSample, Engine, Language, Locale, ModelState, Recording, TinyAsrLanguage,
        Update,
    },
};

const LANGUAGE: u64 = 287_200;
const CHECK: u64 = LANGUAGE + 1;
const INSTALL: u64 = LANGUAGE + 2;
const START: u64 = LANGUAGE + 3;
const SAMPLE: u64 = LANGUAGE + 4;
const FINISH: u64 = LANGUAGE + 5;
const CANCEL: u64 = LANGUAGE + 6;
const PLAY: u64 = LANGUAGE + 7;
const PLATFORM: u64 = LANGUAGE + 8;
const TINY_ASR: u64 = LANGUAGE + 9;
const FRENCH_SAMPLE: u64 = LANGUAGE + 10;
const MIXED_SAMPLE: u64 = LANGUAGE + 11;
const AUTO_OPTION: u64 = 1;
const MULTILINGUAL_OPTION: u64 = 100;
const TINY_ASR_DEMO: bool = cfg!(all(
    debug_assertions,
    any(target_os = "macos", target_arch = "wasm32")
));

fn key(window: u64, name: &str) -> String {
    format!("live-transcription:{window}:{name}")
}
fn value<'a>(model: &'a Model, window: u64, name: &str) -> &'a str {
    model.get(&key(window, name))
}
fn engine(model: &Model, window: u64) -> Engine {
    if TINY_ASR_DEMO && value(model, window, "engine") != "platform" {
        Engine::TinyAsr
    } else {
        Engine::Platform
    }
}
fn languages(engine: Engine) -> impl Iterator<Item = (u64, TinyAsrLanguage)> {
    live::tinyasr_languages()
        .enumerate()
        .filter(move |(_, lang)| engine == Engine::TinyAsr || lang.detector_class.is_some())
        .map(|(index, language)| (2 + index as u64, language))
}

fn language_options(engine: Engine) -> Vec<SelectOption> {
    let auto = (engine == Engine::TinyAsr).then(|| SelectOption::new(AUTO_OPTION, "Auto-detect"));
    let mixed = (engine == Engine::TinyAsr)
        .then(|| SelectOption::new(MULTILINGUAL_OPTION, "Mixed languages"));
    auto.into_iter()
        .chain(mixed)
        .chain(
            languages(engine)
                .map(|(id, lang)| SelectOption::new(id, lang.name).keywords(lang.locale)),
        )
        .collect()
}

fn select(options: &[SelectOption], enabled: bool) -> Select<'_> {
    Select::new(LANGUAGE, LANGUAGE, "Speech language", options)
        .searchable(true)
        .popup_width(320.0)
        .max_list_height(265.0)
        .enabled(enabled)
}

fn picker(model: &Model, window: u64, engine: Engine) -> SelectState {
    let mut state = SelectState::load(model, window, LANGUAGE);
    let auto = engine == Engine::TinyAsr;
    let valid = (auto
        && state
            .selected()
            .iter()
            .any(|id| matches!(*id, AUTO_OPTION | MULTILINGUAL_OPTION)))
        || languages(engine).any(|(id, _)| state.selected().contains(&id));
    if !valid {
        let previous = value(model, window, "language");
        let starter = languages(engine)
            .find(|(_, lang)| lang.locale == previous)
            .map(|(id, _)| id);
        state.set_selected([starter.unwrap_or(if auto { AUTO_OPTION } else { 2 })]);
    }
    state
}

fn selected_tag(state: &SelectState, engine: Engine) -> &'static str {
    if engine == Engine::TinyAsr && state.selected().contains(&MULTILINGUAL_OPTION) {
        return "mul";
    }
    languages(engine)
        .find(|(id, _)| state.selected().contains(id))
        .map_or("auto", |(_, lang)| lang.locale)
}

fn display_download(received: u64, total: Option<u64>) -> String {
    let mib = |bytes| bytes as f64 / 1_048_576.0;
    if let Some(total) = total {
        format!("Downloading · {:.1} / {:.1} MiB", mib(received), mib(total))
    } else {
        format!("Downloading · {:.1} MiB", mib(received))
    }
}

fn is_sample(action: u64) -> bool {
    matches!(action, SAMPLE | FRENCH_SAMPLE | MIXED_SAMPLE)
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let window = cx.view.window;
    let read = |name| value(cx.model, window, name);
    let selected = engine(cx.model, window);
    let options = language_options(selected);
    let picker = picker(cx.model, window, selected);
    let tag = selected_tag(&picker, selected);
    let active = !read("active").is_empty();
    let idle = !active && read("installing") != "yes";
    let status = Node::label()
        .semantic(Semantic::Status)
        .text(read("status"));
    let localized = Node::row().gap(8.0).wrap(true).children([
        button("Check language", CHECK, false).enabled(idle),
        button("Install language", INSTALL, true).enabled(idle),
    ]);
    let controls = Node::row().gap(8.0).wrap(true).children([
        button("Record", START, true).enabled(idle),
        button("Finish", FINISH, false).enabled(read("capture") == "started"),
        button("Cancel", CANCEL, false).enabled(active),
    ]);
    vec![card(
        "Voice message",
        if selected == Engine::TinyAsr {
            "TinyASR · 23 languages with automatic detection"
        } else {
            "On-device recognition"
        },
        Node::column()
            .gap(12.0)
            .children(TINY_ASR_DEMO.then(|| {
                Node::row().gap(8.0).wrap(true).children([
                    button("TinyASR", TINY_ASR, selected == Engine::TinyAsr).enabled(idle),
                    button("System recognizer", PLATFORM, selected == Engine::Platform)
                        .enabled(idle),
                ])
            }))
            .child(select(&options, idle).render(&picker))
            .child(localized)
            .child(controls)
            .children((selected == Engine::TinyAsr).then(|| {
                Node::row()
                    .gap(8.0)
                    .wrap(true)
                    .children(
                        matches!(tag, "auto" | "en-US")
                            .then(|| button("Run English sample", SAMPLE, false).enabled(idle)),
                    )
                    .children(
                        matches!(tag, "auto" | "fr-FR").then(|| {
                            button("Run French sample", FRENCH_SAMPLE, false).enabled(idle)
                        }),
                    )
                    .children(
                        (tag == "mul")
                            .then(|| button("Run mixed sample", MIXED_SAMPLE, false).enabled(idle)),
                    )
            }))
            .child(status)
            .children(
                (!read("detected").is_empty())
                    .then(|| caption(read("detected")).semantic(Semantic::Status)),
            )
            .children(
                (tag == "mul" && !read("language_path").is_empty())
                    .then(|| caption(read("language_path"))),
            )
            .children(
                (!read("committed").is_empty())
                    .then(|| Node::label().wrap(true).text(read("committed"))),
            )
            .children(
                (!read("draft").is_empty())
                    .then(|| caption(read("draft")).semantic(Semantic::Status)),
            )
            .children((!read("audio").is_empty()).then(|| button("Play recording", PLAY, false))),
    )]
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    let id = action.id;
    if !(LANGUAGE..=MIXED_SAMPLE).contains(&id) {
        return false;
    }
    let window = action.window;
    let active = value(model, window, "active")
        .parse()
        .ok()
        .and_then(Recording::new);
    let locked = active.is_some() || value(model, window, "installing") == "yes";
    let engine = engine(model, window);
    let options = language_options(engine);
    let mut state = picker(model, window, engine);
    let tag = selected_tag(&state, engine);
    let automatic = matches!(tag, "auto" | "mul");
    if let Some(reply) = action.system_reply() {
        match Update::from_reply(&reply) {
            Some(Update::Model(state)) => {
                let message = match state {
                    ModelState::Available if automatic => "Language detector ready".to_owned(),
                    ModelState::Downloadable if automatic => {
                        "Language detector ready to download".to_owned()
                    }
                    ModelState::Available => "Language pack ready".to_owned(),
                    ModelState::Downloadable => "Language pack ready to download".to_owned(),
                    ModelState::Unavailable => "Language pack unavailable".to_owned(),
                    ModelState::Downloading { received, total } => {
                        display_download(received, total)
                    }
                };
                if !matches!(state, ModelState::Downloading { .. }) {
                    model.set(key(window, "installing"), "");
                }
                model.set(key(window, "status"), message);
            }
            Some(Update::Started(recording)) if active == Some(recording) => {
                model.set(key(window, "capture"), "started");
                model.set(
                    key(window, "status"),
                    if automatic {
                        "Identifying the spoken language…"
                    } else if is_sample(id) {
                        "Recognizing the streamed sample"
                    } else {
                        "Recording"
                    },
                );
            }
            Some(Update::Language {
                recording,
                locale,
                confidence_percent,
            }) if active == Some(recording) => {
                let name = live::tinyasr_language(locale.as_str())
                    .map_or(locale.as_str(), |lang| lang.name);
                if tag == "mul" {
                    let old = value(model, window, "language_path");
                    let path = if old.is_empty() || old.len() > 350 {
                        name.into()
                    } else {
                        format!("{old} → {name}")
                    };
                    model.set(key(window, "language_path"), path);
                }
                let message = if let Some(score) = confidence_percent {
                    model.set(key(window, "last_language"), locale.as_str());
                    format!("Detected {name} · {score}%")
                } else {
                    format!("Using {name} · language uncertain")
                };
                model.set(key(window, "detected"), message);
                model.set(key(window, "status"), "Preparing recognition…");
            }
            Some(Update::Preparing {
                recording,
                received,
                total,
            }) if active == Some(recording) => {
                model.set(key(window, "status"), display_download(received, total));
            }
            Some(Update::Text(recording, text)) if active == Some(recording) => {
                if value(model, window, "capture") == "started" {
                    model.set(
                        key(window, "status"),
                        if is_sample(id) {
                            "Recognizing the streamed sample"
                        } else {
                            "Recording"
                        },
                    );
                }
                model.set(key(window, "committed"), text.committed);
                model.set(key(window, "draft"), text.draft);
            }
            Some(Update::Saved {
                recording, locator, ..
            }) if active == Some(recording) => {
                model.set(key(window, "audio"), locator);
            }
            Some(Update::Ended(recording)) if active == Some(recording) => {
                model.set(key(window, "active"), "");
                model.set(key(window, "capture"), "");
                model.set(
                    key(window, "status"),
                    if is_sample(id) {
                        "Sample complete"
                    } else {
                        "Recording complete"
                    },
                );
            }
            None if let Some(error) = reply.message() => {
                if id == START || is_sample(id) {
                    model.set(key(window, "active"), "");
                    model.set(key(window, "capture"), "");
                }
                if matches!(id, INSTALL | CHECK) {
                    model.set(key(window, "installing"), "");
                }
                model.set(key(window, "status"), error);
            }
            _ => {}
        }
        return true;
    }
    if id == LANGUAGE {
        if select(&options, !locked).update(&mut state, action, commands) {
            state.store(model, window, LANGUAGE);
            if selected_tag(&state, engine) != tag {
                model.set(key(window, "status"), "");
            }
        }
        return true;
    }
    if action.kind != ActionKind::Press {
        return true;
    }
    if matches!(id, PLATFORM | TINY_ASR) && !locked {
        model.set(
            key(window, "engine"),
            if id == TINY_ASR {
                "tinyasr"
            } else {
                "platform"
            },
        );
        model.set(key(window, "status"), "");
        return true;
    }
    let locale = Locale::new(tag).expect("Storybook uses validated speech locales");
    let previous = Locale::new(value(model, window, "last_language"));
    let language = match tag {
        "auto" => Language::Automatic {
            preferred: previous.as_ref(),
        },
        "mul" => Language::Multilingual {
            preferred: previous.as_ref(),
        },
        _ => Language::Fixed(&locale),
    };
    let request = match id {
        CHECK if !locked => {
            model.set(key(window, "installing"), "yes");
            model.set(key(window, "status"), "Checking language pack…");
            live::model_for(id, engine, language)
        }
        INSTALL if !locked => {
            model.set(key(window, "installing"), "yes");
            model.set(key(window, "status"), "Preparing language pack…");
            live::install_for(id, engine, language)
        }
        START | SAMPLE | FRENCH_SAMPLE | MIXED_SAMPLE if !locked => {
            let next = value(model, window, "sequence")
                .parse::<u64>()
                .unwrap_or(0)
                .wrapping_add(1)
                .max(1);
            let recording = Recording::new(next).expect("nonzero recording ID");
            let old = value(model, window, "audio");
            if old.starts_with("blob:") {
                commands.push(WindowCommand::ReleaseFile(old.to_owned()));
            }
            for name in ["committed", "draft", "audio", "detected", "language_path"] {
                model.set(key(window, name), "");
            }
            model.set(key(window, "sequence"), next.to_string());
            model.set(key(window, "active"), next.to_string());
            model.set(key(window, "status"), "Opening recorder…");
            if is_sample(id) {
                let clip = match id {
                    SAMPLE => DemoSample::English,
                    FRENCH_SAMPLE => DemoSample::French,
                    _ => DemoSample::Multilingual,
                };
                recording.sample_in(id, language, clip)
            } else {
                recording.start_in(id, engine, language)
            }
        }
        FINISH
            if value(model, window, "capture") == "started"
                && let Some(recording) = active =>
        {
            model.set(key(window, "capture"), "finalizing");
            model.set(key(window, "status"), "Finalizing…");
            recording.finish(id)
        }
        CANCEL if let Some(recording) = active => {
            model.set(key(window, "active"), "");
            model.set(key(window, "capture"), "");
            for name in ["committed", "draft", "detected", "language_path"] {
                model.set(key(window, name), "");
            }
            model.set(key(window, "status"), "Recording cancelled");
            recording.cancel(id)
        }
        PLAY if let Some(source) = ffcrate::audio::Source::new(value(model, window, "audio")) => {
            ffcrate::audio::Player::new(PLAY).open(
                PLAY,
                &source,
                ffcrate::audio::PlaybackOptions {
                    autoplay: true,
                    ..Default::default()
                },
            )
        }
        _ => return true,
    };
    commands.push(request.into());
    true
}
