use ffcrate::{
    Action, ActionKind, FlexWrap, Model, Node, Semantic, WindowCommand,
    media::{
        Facing, Output,
        stream::{Input, Pcm, RecordingFormat, Stream, VideoFrame},
    },
    system::{Reply, Status},
};

use crate::{button, caption, card, catalog::StoryView};

const CAMERA: u64 = 285_080;
const DISPLAY: u64 = CAMERA + 1;
const MICROPHONE: u64 = CAMERA + 2;
const FORMATS: u64 = CAMERA + 3;
const RECORD: u64 = CAMERA + 4;
const PREVIEW: u64 = CAMERA + 5;
const FRAME: u64 = CAMERA + 6;
const FINISH: u64 = CAMERA + 7;
const CLOSE: u64 = CAMERA + 8;
const VIDEO: u64 = CAMERA + 9;
const PCM: u64 = CAMERA + 10;
const STREAM: Stream = Stream(CAMERA);

fn key(window: u64, name: &str) -> String {
    format!("media-stream:{window}:{name}")
}

pub(super) fn story(cx: &StoryView<'_>) -> Node {
    let window = cx.view.window;
    let get = |name| cx.model.get(&key(window, name));
    let controls = |items: &[(&str, u64)]| {
        Node::row().gap(6.0).flex_wrap(FlexWrap::Wrap).children(
            items
                .iter()
                .map(|(name, action)| button(name, *action, false)),
        )
    };
    card(
        "Shared media capture",
        "Use one source for preview, snapshots and recording. Ask the host which formats the source can record.",
        Node::column()
            .gap(8.0)
            .child(controls(&[
                ("Capture camera", CAMERA),
                ("Capture screen", DISPLAY),
                ("Capture microphone", MICROPHONE),
            ]))
            .child(controls(&[
                ("Check formats", FORMATS),
                ("Start recording", RECORD),
                ("Show live preview", PREVIEW),
                ("Save frame", FRAME),
                ("Finish recording", FINISH),
                ("Close source", CLOSE),
            ]))
            .children(
                ["status", "frames", "pcm", "formats", "recording"]
                    .into_iter()
                    .filter_map(|name| {
                        let value = get(name);
                        (!value.is_empty()).then(|| caption(value).semantic(Semantic::Status))
                    }),
            )
            .children((!get("image").is_empty()).then(|| {
                Node::picture()
                    .src(get("image"))
                    .height(120.0)
                    .accessible_name("Frame from shared media")
            })),
    )
}

pub(super) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    let id = action.id;
    if !(CAMERA..=PCM).contains(&id) {
        return false;
    }
    let window = action.window;
    if let Some(reply) = action.system_reply() {
        receive(model, window, id, &reply, commands);
        return true;
    }
    if action.kind != ActionKind::Press {
        return false;
    }
    let request = match id {
        CAMERA => STREAM.capture(
            id,
            Input::Camera {
                microphone: false,
                facing: Facing::Back,
            },
        ),
        DISPLAY => STREAM.capture(
            id,
            Input::Display {
                system_audio: false,
            },
        ),
        MICROPHONE => STREAM.capture(id, Input::Microphone),
        FORMATS => STREAM.recording_formats(id),
        RECORD => STREAM.record(id),
        PREVIEW => STREAM.preview(id),
        FRAME => STREAM.frame(id, 240, 160),
        FINISH => STREAM.finish_recording(id),
        CLOSE => STREAM.close(id),
        _ => return false,
    };
    model.set(key(window, "status"), "Waiting for the media host…");
    commands.push(request.into());
    true
}

fn receive(
    model: &mut Model,
    window: u64,
    id: u64,
    reply: &Reply,
    commands: &mut Vec<WindowCommand>,
) {
    if reply.status != Status::Ready {
        model.set(
            key(window, "status"),
            reply.message().unwrap_or("Media operation failed"),
        );
        return;
    }
    match id {
        CAMERA | DISPLAY | MICROPHONE => match reply.fields() {
            [label, _, audio, video] if label == "stream" => {
                for name in ["frames", "pcm", "formats", "image", "recording"] {
                    model.set(key(window, name), "");
                }
                model.set(key(window, "status"), "Source ready");
                if video != "0" {
                    commands.push(STREAM.observe_video(VIDEO, 3).into());
                }
                if audio != "0" {
                    commands.push(STREAM.observe_pcm(PCM).into());
                }
                commands.push(STREAM.recording_formats(FORMATS).into());
            }
            [label, _, media] if label == "track_ended" => {
                model.set(key(window, "status"), format!("The {media} track ended"))
            }
            _ => {}
        },
        VIDEO => {
            if let Some(frame) = VideoFrame::from_reply(reply) {
                model.set(
                    key(window, "frames"),
                    format!(
                        "Frame {} · {} × {} · {:.1}s",
                        frame.sequence, frame.width, frame.height, frame.timestamp_seconds
                    ),
                );
            }
        }
        PCM => {
            if let Some(chunk) = Pcm::from_reply(reply)
                && chunk.sequence % 10 == 1
            {
                model.set(
                    key(window, "pcm"),
                    format!(
                        "PCM16 · {} Hz · block {}",
                        chunk.sample_rate, chunk.sequence
                    ),
                );
            }
        }
        FORMATS => {
            if let Some(formats) = RecordingFormat::from_reply(reply) {
                let formats = formats
                    .iter()
                    .map(|format| format.name())
                    .collect::<Vec<_>>()
                    .join(", ");
                let detail = if formats.is_empty() {
                    "No explicit recording format reported".into()
                } else {
                    format!("Recording formats · {formats}")
                };
                model.set(key(window, "formats"), detail);
                if model.get(&key(window, "status")) == "Waiting for the media host…" {
                    model.set(key(window, "status"), "Source ready");
                }
            }
        }
        RECORD => model.set(key(window, "status"), "Recording from the active source"),
        PREVIEW => model.set(key(window, "status"), "Live preview open"),
        FRAME => {
            if let Some(file) = Output::from_reply(reply) {
                model.set(key(window, "image"), &file.locator);
                model.set(key(window, "status"), "Frame saved");
            }
        }
        FINISH => {
            if let Some(file) = Output::from_reply(reply) {
                model.set(
                    key(window, "recording"),
                    format!("Recording saved · {}", file.mime_type),
                );
                model.set(key(window, "status"), "Source remains active");
            }
        }
        CLOSE => {
            for name in ["frames", "pcm", "formats"] {
                model.set(key(window, name), "");
            }
            model.set(key(window, "status"), "Source closed");
        }
        _ => {}
    }
}
