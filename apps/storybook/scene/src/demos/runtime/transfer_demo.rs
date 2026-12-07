use crate::{
    button, card,
    catalog::{Platform, StoryView},
};
use ffcrate::{
    Action, ActionKind, FileDropZone, Model, Node, Semantic, WindowCommand,
    share::{Attachment, Incoming, ShareTarget},
    transfer::{Client, Control, Download, Progress, State},
};

const START: u64 = 287_000;
const ENQUEUE: u64 = START;
const INSPECT: u64 = START + 1;
const ADVANCE: u64 = START + 2;
const COMPLETE: u64 = START + 3;
const PAUSE: u64 = START + 4;
const RESUME: u64 = START + 5;
const CANCEL: u64 = START + 6;
const SELECT: u64 = START + 7;
const PDF: u64 = START + 8;
const IMPORT: u64 = START + 9;
const INBOX: u64 = START + 10;
const ACK: u64 = START + 11;
const RELEASE: u64 = START + 12;
const SYSTEM_START: u64 = START + 13;
const SYSTEM_INSPECT: u64 = START + 14;
const SYSTEM_PAUSE: u64 = START + 15;
const SYSTEM_RESUME: u64 = START + 16;
const SYSTEM_CANCEL: u64 = START + 17;
const JOB: u64 = 1;
const SYSTEM_JOB: u64 = 2;
const SAMPLE: &[u8] = include_bytes!("../../../../assets/sample-report.pdf");
const SYSTEM_SAMPLE: &str =
    "https://www.w3.org/WAI/ER/tests/xhtml/testfiles/resources/pdf/dummy.pdf";
const SYSTEM_DIGEST: &str = "3df79d34abbca99308e79cb94461c1893582604d68329a41fd4bec1885e6adb4";

fn key(window: u64, name: &str) -> String {
    format!("transfer-demo:{window}:{name}")
}
fn client() -> Client {
    Client::new("local.factory.ffcrate.storybook").expect("Storybook namespace")
}
fn inbox() -> ShareTarget {
    ShareTarget::new("local.factory.ffcrate.storybook").expect("Storybook namespace")
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let value = |name| cx.model.get(&key(cx.view.window, name));
    let row = Node::row().gap(8.0).wrap(true).children([
        button("Prepare sample PDF", ENQUEUE, true),
        button("Restore checkpoint", INSPECT, false),
        button("Save next chunk", ADVANCE, false),
        button("Finish download", COMPLETE, false),
        button("Pause", PAUSE, false),
        button("Resume", RESUME, false),
        button("Cancel", CANCEL, false),
    ]);
    let mut stories = vec![
        card(
            "Receive a PDF",
            "Choose or drop a PDF. System share deliveries appear here when the app is registered as a target.",
            Node::column()
                .gap(12.0)
                .child(FileDropZone::new(SELECT, SELECT, "Choose PDF").extensions(&["pdf"]))
                .child(button("Read incoming share", INBOX, false))
                .child(
                    Node::label()
                        .semantic(Semantic::Status)
                        .text(value("incoming")),
                )
                .children((!value("preview").is_empty()).then(|| {
                    Node::picture()
                        .src(value("preview"))
                        .semantic(Semantic::FileImage)
                        .accessible_name("Received PDF, first page")
                        .height(200.0)
                })),
        ),
        card(
            "Resume a download",
            "Prepare the PDF and save one chunk. Restart the app or reload this page, then restore the checkpoint and finish.",
            Node::column().gap(12.0).child(row).child(
                Node::label()
                    .semantic(Semantic::Status)
                    .text(value("progress")),
            ),
        ),
    ];
    if cx.platform != Platform::Web {
        stories.push(card("System download", "Download the W3C sample PDF. Leave the app and refresh when you return to verify the file.",
            Node::column().gap(12.0)
                .child(Node::row().gap(8.0).wrap(true).children([
                    button("Download with OS", SYSTEM_START, true),
                    button("Refresh download", SYSTEM_INSPECT, false),
                ]))
                .child(Node::row().gap(8.0).wrap(true).children([
                    button("Pause download", SYSTEM_PAUSE, false),
                    button("Resume download", SYSTEM_RESUME, false),
                ]))
                .child(Node::row().gap(8.0).wrap(true).children([
                    button("Cancel download", SYSTEM_CANCEL, false),
                ]))
                .child(Node::label().semantic(Semantic::Status).text(value("system-progress")))));
    }
    stories
}

pub(crate) fn read_share(commands: &mut Vec<WindowCommand>) {
    commands.push(inbox().read(INBOX).into());
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    if !(START..=SYSTEM_CANCEL).contains(&action.id) {
        return false;
    }
    let window = action.window;
    let system = (SYSTEM_START..=SYSTEM_CANCEL).contains(&action.id);
    let progress = if system {
        "system-progress"
    } else {
        "progress"
    };
    if action.id == SELECT {
        if let Some(file) = action.selected_files().into_iter().next() {
            model.set(key(window, "incoming"), "Importing PDF…");
            commands.push(
                inbox()
                    .import(
                        IMPORT,
                        &Attachment {
                            name: file.name,
                            media_type: file.media_type.unwrap_or_else(|| "application/pdf".into()),
                            source: file.source,
                        },
                    )
                    .into(),
            );
        }
        return true;
    }
    if let Some(reply) = action.system_reply() {
        if matches!(action.id, IMPORT | INBOX) {
            if let Some(item) = Incoming::from_reply(&reply) {
                let old = model.get(&key(window, "item"));
                if !old.is_empty() && old != item.id {
                    commands.push(inbox().release(RELEASE, old).into());
                }
                model.set(key(window, "item"), &item.id);
                model.set(
                    key(window, "incoming"),
                    item.attachments.first().map_or_else(
                        || {
                            format!(
                                "Received share · {}",
                                if item.text.is_empty() {
                                    &item.url
                                } else {
                                    &item.text
                                }
                            )
                        },
                        |file| {
                            format!(
                                "Received {} · {}",
                                if file.media_type == "application/pdf" {
                                    "PDF"
                                } else {
                                    "file"
                                },
                                file.name
                            )
                        },
                    ),
                );
                if let Some(file) = item.attachments.first()
                    && file.media_type == "application/pdf"
                    && !file.source.starts_with("blob:")
                    && let Some(document) = ffcrate::pdf::Document::open(file.source.as_str())
                {
                    commands.push(document.render(PDF, 0, 480, 320).into());
                }
                commands.push(inbox().acknowledge(ACK, &item.id).into());
            } else {
                model.set(
                    key(window, "incoming"),
                    reply.message().unwrap_or("No pending shares"),
                );
            }
            return true;
        }
        if matches!(action.id, ACK | RELEASE) {
            return true;
        }
        if action.id == PDF {
            if let Some(image) = ffcrate::pdf::Output::from_reply(&reply) {
                model.set(key(window, "preview"), image.locator);
            } else if let Some(error) = reply.message() {
                model.set(key(window, "incoming"), error);
            }
            return true;
        }
        if let Some(job) = Progress::from_reply(&reply) {
            let total = job
                .total
                .map_or_else(|| "unknown".into(), |total| total.to_string());
            let message = if job.state == State::Complete {
                format!("Verified PDF · {} bytes · SHA-256 matched", job.received)
            } else {
                let [prefix, separator] = if action.id == INSPECT {
                    ["Restored checkpoint", " · "]
                } else {
                    ["", ""]
                };
                let failure = job
                    .error
                    .as_deref()
                    .map_or_else(String::new, |error| format!(" · {error}"));
                format!(
                    "{prefix}{separator}{:?} · {} of {total} bytes{failure}",
                    job.state, job.received
                )
            };
            model.set(key(window, progress), message);
            if action.id == COMPLETE
                && job.state == State::Queued
                && model.get(&key(window, "run")) == "yes"
            {
                commands.push(client().control(COMPLETE, JOB, Control::Advance).into());
            }
        } else if let Some(error) = reply.message() {
            model.set(key(window, progress), error);
        }
        return true;
    }
    if action.kind != ActionKind::Press {
        return true;
    }
    if system {
        model.set(key(window, progress), "Checking system download…");
    }
    model.set(
        key(window, "run"),
        if action.id == COMPLETE { "yes" } else { "" },
    );
    let request = match action.id {
        ENQUEUE => {
            let Some(job) = Download::new(
                JOB,
                model.get("sample-pdf"),
                "sample-report.pdf",
                ffcrate::crypto::sha256(SAMPLE),
                SAMPLE.len() as u64,
            )
            .map(|job| job.chunk_size(128)) else {
                return true;
            };
            client().enqueue(ENQUEUE, &job)
        }
        INSPECT => client().control(INSPECT, JOB, Control::Inspect),
        ADVANCE | COMPLETE => client().control(action.id, JOB, Control::Advance),
        PAUSE => client().control(PAUSE, JOB, Control::Pause),
        RESUME => client().control(RESUME, JOB, Control::Resume),
        CANCEL => client().control(CANCEL, JOB, Control::Cancel),
        INBOX => inbox().read(INBOX),
        SYSTEM_START => {
            let digest = ffcrate::system::wire::unhex(SYSTEM_DIGEST)
                .and_then(|bytes| bytes.try_into().ok())
                .expect("W3C sample SHA-256");
            let job = Download::new(SYSTEM_JOB, SYSTEM_SAMPLE, "w3c-sample.pdf", digest, 13_264)
                .expect("W3C sample download");
            client().enqueue_background(SYSTEM_START, &job)
        }
        SYSTEM_INSPECT => client().control(SYSTEM_INSPECT, SYSTEM_JOB, Control::Inspect),
        SYSTEM_PAUSE => client().control(SYSTEM_PAUSE, SYSTEM_JOB, Control::Pause),
        SYSTEM_RESUME => client().control(SYSTEM_RESUME, SYSTEM_JOB, Control::Resume),
        SYSTEM_CANCEL => client().control(SYSTEM_CANCEL, SYSTEM_JOB, Control::Cancel),
        _ => return true,
    };
    commands.push(request.into());
    true
}
