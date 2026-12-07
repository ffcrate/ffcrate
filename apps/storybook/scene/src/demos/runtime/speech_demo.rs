use crate::{button, card, catalog::StoryView};
use ffcrate::{
    Action, ActionKind, Field, Model, Node, Semantic, WindowCommand,
    speech::{self, Locale, ModelState, Recognition, Synthesis},
};

const START: u64 = 287_100;
const LANGUAGE: u64 = START;
const CHECK: u64 = START + 1;
const INSTALL: u64 = START + 2;
const LISTEN: u64 = START + 3;
const FINISH: u64 = START + 4;
const CANCEL: u64 = START + 5;
const SAY: u64 = START + 6;

fn key(window: u64, name: &str) -> String {
    format!("speech:{window}:{name}")
}
fn tag(model: &Model, window: u64) -> &str {
    let value = model.get(&key(window, "language"));
    if value.is_empty() { "en-US" } else { value }
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let window = cx.view.window;
    vec![card(
        "On-device speech",
        "Check the language pack, install it if required and dictate into the microphone.",
        Node::column()
            .gap(12.0)
            .child(Field::new(LANGUAGE, LANGUAGE, "Language tag").value(tag(cx.model, window)))
            .child(Node::row().gap(8.0).wrap(true).children([
                button("Check model", CHECK, false),
                button("Install model", INSTALL, true),
                button("Start listening", LISTEN, false),
                button("Finish", FINISH, false),
                button("Cancel", CANCEL, false),
                button("Speak sample", SAY, false),
            ]))
            .child(
                Node::label()
                    .semantic(Semantic::Status)
                    .text(cx.model.get(&key(window, "status"))),
            )
            .child(
                Node::label()
                    .semantic(Semantic::Status)
                    .text(cx.model.get(&key(window, "transcript"))),
            ),
    )]
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    if !(START..=SAY).contains(&action.id) {
        return false;
    }
    let window = action.window;
    if let Some(reply) = action.system_reply() {
        if let Some(value) = Recognition::from_reply(&reply).filter(|_| action.id == LISTEN) {
            match value {
                Recognition::Transcript {
                    text, final_result, ..
                } => {
                    if final_result {
                        let prefix = model.get(&key(window, "committed"));
                        let joined = if prefix.is_empty() {
                            text
                        } else {
                            format!("{prefix} {text}")
                        };
                        model.set(key(window, "committed"), &joined);
                        model.set(key(window, "transcript"), joined);
                    } else {
                        let prefix = model.get(&key(window, "committed"));
                        model.set(
                            key(window, "transcript"),
                            format!("{prefix} {text}").trim().to_owned(),
                        );
                    }
                }
                Recognition::Listening => model.set(key(window, "status"), "Listening on device"),
                Recognition::Ended => model.set(key(window, "status"), "Recognition finished"),
            }
        } else if let Some(state) = ModelState::from_reply(&reply) {
            model.set(key(window, "status"), format!("Model · {state:?}"));
        } else if let Some(error) = reply.message() {
            model.set(key(window, "status"), error);
        }
        return true;
    }
    if action.id == LANGUAGE && action.kind == ActionKind::Change {
        model.set(key(window, "language"), &action.value);
        return true;
    }
    if action.kind != ActionKind::Press {
        return true;
    }
    let Some(locale) = Locale::new(tag(model, window)) else {
        model.set(key(window, "status"), "Enter a valid language tag");
        return true;
    };
    let id = action.id;
    let request = match id {
        CHECK => speech::check_model(id, &locale),
        INSTALL => speech::install_model(id, &locale),
        LISTEN => {
            model.set(key(window, "transcript"), "");
            model.set(key(window, "committed"), "");
            speech::listen(id, &locale)
        }
        FINISH => speech::finish_listening(id),
        CANCEL => speech::cancel_listening(id),
        SAY => Synthesis {
            text: "The project summary is ready.",
            locale: &locale,
            voice: None,
            rate: 1.0,
            pitch: 1.0,
        }
        .speak(id)
        .expect("sample text"),
        _ => return true,
    };
    model.set(
        key(window, "status"),
        if id == INSTALL {
            "Installing model…"
        } else {
            "Waiting for speech service…"
        },
    );
    commands.push(request.into());
    true
}
