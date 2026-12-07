use ffcrate::{Action, ActionKind, Model, Node, WindowCommand, component, hooks::Scope};

use crate::{Positive, button, caption, catalog::StoryView, label};

pub const PROGRAM: u64 = 39_204;
const COMPONENT: u64 = 39_203;

pub(crate) fn page(cx: &StoryView<'_>) -> Vec<Node> {
    vec![Scope::render(cx.model, cx.view, COMPONENT, demo)]
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    Scope::dispatch(model, action, commands, COMPONENT, demo)
}

/// One CPU-bound slice of the same calculation on native and Wasm workers.
pub fn load_batch(mut checksum: u32) -> u32 {
    for index in 0..65_536_u32 {
        checksum = (checksum ^ index)
            .wrapping_mul(0x045d_9f3b)
            .rotate_left(13)
            .wrapping_add(0x9e37_79b9);
    }
    checksum
}

#[component]
fn demo(cx: &mut Scope<'_>) -> Node {
    let presses = use_state(|| 0_u32);
    let tap = on_press(|event| {
        presses.update(event, |count| count.saturating_add(1))
    });
    Node::column()
        .gap(12.0)
        .child(button(&format!("Tap UI · {}", presses.get()), tap, false))
        .child(cx.child("scan", |cx| workload(cx, "Scan", 30)))
        .child(cx.child("aggregate", |cx| workload(cx, "Aggregate", 45)))
}

#[component]
fn workload(cx: &mut Scope<'_>, name: &str, seconds: u32) -> Node {
    let phase = use_state(|| String::from("Ready"));
    let result = use_state(String::new);
    let worker = cx.use_worklet(name, PROGRAM);
    let start = on_press(|event| {
        phase.set(event, "Running".into());
        result.set(event, "Waiting for first result…".into());
        worker.spawn(event);
        worker.run(event, seconds.to_string());
    });
    let cancel = on_press(|event| {
        phase.set(event, "Cancelling".into());
        worker.cancel(event);
    });
    cx.on_worklet(&worker, |event| match event.action.kind {
        ActionKind::WorkletProgress => result.set(event, event.action.value.clone()),
        ActionKind::WorkletSucceeded | ActionKind::WorkletFailed => {
            let phase_text = if event.action.kind == ActionKind::WorkletSucceeded {
                "Finished"
            } else {
                "Failed"
            };
            phase.set(event, phase_text.into());
            result.set(event, event.action.value.clone());
            worker.stop(event);
        }
        ActionKind::WorkletCancelled => {
            phase.set(event, "Cancelled".into());
            worker.stop(event);
        }
        _ => {}
    });
    let busy = matches!(phase.get().as_str(), "Running" | "Cancelling");
    crate::card(
        &format!("{name} · {seconds} s"),
        "Reports the current checksum every second, then exits.",
        Node::column()
            .gap(8.0)
            .child(Node::row().gap(8.0).children([
                button(&format!("Start {name}"), start, true).enabled(!busy),
                button(&format!("Cancel {name}"), cancel, false).enabled(phase.get() == "Running"),
            ]))
            .child(label(phase.get(), 14.0, Positive).semantic(ffcrate::Semantic::Status))
            .child(caption(result.get())),
    )
}
