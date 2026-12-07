use ffcrate::{
    Action, ActionKind, Align, Button, ButtonVariant, ColorRole, FlexWrap, Model, Node,
    WindowCommand, WorkletCommand,
    devtools::diagnostics::{Report, SourceFrame},
};

use crate::{
    caption, card,
    catalog::{Platform, StoryView},
    label,
};

const WARN: u64 = 14201;
const ERROR: u64 = 14202;
const DROP: u64 = 14203;
const HANG: u64 = 14204;
const WORKLET: u64 = 14205;
const DUPLICATE: u64 = 14206;
const EXCEPTION: u64 = 14207;
const REJECTION: u64 = 14208;
const IMAGE: u64 = 14209;
const LANE: u64 = 14210;
const SIBLING: u64 = 14211;

pub fn browser_case(action: u64) -> u32 {
    match action {
        DROP => 1,
        HANG => 2,
        EXCEPTION => 3,
        REJECTION => 4,
        _ => 0,
    }
}

pub(crate) fn page(cx: &StoryView<'_>) -> Vec<Node> {
    let test_button = |id, title, variant| Node::from(Button::new(id, id, title).variant(variant));
    let duplicate = cx.model.get("diagnostics.duplicate") == "yes";
    let mut signals = Node::row().gap(8.0).flex_wrap(FlexWrap::Wrap).children([
        test_button(WORKLET, "Fail a worklet", ButtonVariant::Secondary),
        test_button(
            DUPLICATE,
            if duplicate {
                "Restore sibling keys"
            } else {
                "Duplicate sibling keys"
            },
            ButtonVariant::Secondary,
        ),
    ]);
    if cx.platform == Platform::Web {
        signals = signals.children([
            test_button(EXCEPTION, "Throw an exception", ButtonVariant::Secondary),
            test_button(REJECTION, "Reject a promise", ButtonVariant::Secondary),
            test_button(IMAGE, "Load a missing image", ButtonVariant::Secondary),
        ]);
    }
    let mut failures = Node::column().gap(9.0).child(signals);
    if duplicate {
        failures = failures.child(Node::row().gap(8.0).children([
            label("First item", 12.0, ColorRole::Secondary).key(SIBLING),
            label("Second item", 12.0, ColorRole::Secondary).key(SIBLING),
        ]));
    }
    if cx.platform == Platform::Web && cx.model.get("diagnostics.image") == "yes" {
        failures = failures.child(
            Node::picture()
                .src(cx.href("assets/diagnostics-example-missing.png"))
                .accessible_name("Diagnostic image fixture")
                .width(104.0)
                .height(40.0),
        );
    }
    vec![
        card(
            "Runtime detection",
            "Run synchronous work on the UI loop. The detector samples the whole foreground app, including input, layout and rendering.",
            Node::column().gap(12.0).children([
                Node::row()
                    .gap(8.0)
                    .flex_wrap(FlexWrap::Wrap)
                    .align(Align::Center)
                    .children([
                        test_button(DROP, "Miss UI callbacks", ButtonVariant::Secondary),
                        test_button(HANG, "Block the UI for 430 ms", ButtonVariant::Secondary),
                    ]),
                caption(
                    "A blocking action can only be reported on-screen when the UI can draw again.",
                ),
            ]),
        ),
        card(
            "Application reports",
            "Emit a warning and a validation error. Open the bottom notice to inspect the report and the Rust source line.",
            Node::row().gap(8.0).flex_wrap(FlexWrap::Wrap).children([
                test_button(WARN, "Emit warning", ButtonVariant::Secondary),
                test_button(ERROR, "Emit error", ButtonVariant::Primary),
            ]),
        ),
        card(
            "Automatic reports",
            "Trigger failures in the app and its worker.",
            failures,
        ),
        label(
            "Dismissed reports stay available in Dev menu → Diagnostics.",
            13.0,
            ColorRole::Secondary,
        )
        .wrap(true),
    ]
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    if action.kind != ActionKind::Press {
        return false;
    }
    match action.id {
        WARN => {
            let line = line!() + 1;
            if model.get("project.workspace").is_empty() {
                let frame = SourceFrame::new(file!(), line, 13)
                    .excerpt(include_str!("diagnostics_demo.rs"));
                commands.push(WindowCommand::DebugDiagnostic(
                    Report::warning("Using the default work centre").source(frame),
                ));
            }
        }
        ERROR => validate_item_limit(model, commands),
        WORKLET => {
            commands.extend([
                WindowCommand::Worklet(WorkletCommand::Spawn {
                    lane: LANE,
                    program: crate::LOAD_PROGRAM,
                    name: "Diagnostic sample".into(),
                }),
                WindowCommand::Worklet(WorkletCommand::Run {
                    lane: LANE,
                    input: "invalid duration".into(),
                }),
            ]);
        }
        DUPLICATE => {
            let value = if model.get("diagnostics.duplicate") == "yes" {
                ""
            } else {
                "yes"
            };
            model.set("diagnostics.duplicate", value);
        }
        IMAGE => {
            let value = if model.get("diagnostics.image") == "yes" {
                ""
            } else {
                "yes"
            };
            model.set("diagnostics.image", value);
        }
        DROP | HANG => {
            // The browser fixture schedules its own work against requestAnimationFrame.
            #[cfg(not(target_arch = "wasm32"))]
            {
                let delay = if action.id == DROP { 86 } else { 430 };
                std::thread::sleep(std::time::Duration::from_millis(delay));
            }
        }
        _ => return false,
    }
    true
}

fn validate_item_limit(model: &Model, commands: &mut Vec<WindowCommand>) {
    let limit = model.get("project.limit");
    let line = line!() + 1;
    if limit.is_empty() {
        let source = SourceFrame::new(file!(), line, 5);
        let frame = source.excerpt(include_str!("diagnostics_demo.rs"));
        let report = Report::error("Item limit is missing").source(frame);
        commands.push(WindowCommand::DebugDiagnostic(report));
    }
}
