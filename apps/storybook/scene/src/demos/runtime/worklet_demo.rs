use crate::{Muted, Positive, Text, button, caption, label, title};
use ffcrate::{
    Action, ActionKind, Model, Node, View, WindowCommand, component, hooks::Scope, view,
};

pub const PROGRAM: u64 = 39_202;
const COMPONENT: u64 = 39_201;

pub(crate) fn page(model: &Model, view: &View) -> Vec<Node> {
    vec![Scope::render(model, view, COMPONENT, demo)]
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    Scope::dispatch(model, action, commands, COMPONENT, demo)
}

#[component]
fn demo(cx: &mut Scope<'_>) -> Node {
    let phase = use_state(|| String::from("Stopped"));
    let value = use_state(String::new);
    let meter = use_state(|| 0_u32);
    let taps = use_state(|| 0_u32);
    let thread = use_worklet(PROGRAM);

    let spawn = on_press(|event| thread.spawn(event));
    let calculate = |event: &mut ffcrate::hooks::HookEvent<'_>, batches: &str| {
        phase.set(event, "Running".into());
        value.set(event, String::new());
        meter.set(event, 0);
        thread.run(event, batches.to_owned());
    };
    let run = on_press(|event| calculate(event, "48"));
    #[cfg(debug_assertions)]
    let long = on_press(|event| calculate(event, "128"));
    let cancel = on_press(|event| {
        phase.set(event, "Cancelling".into());
        thread.cancel(event);
    });
    let stop = on_press(|event| thread.stop(event));
    let press = on_press(|event| taps.update(event, |count| count + 1));
    cx.on_worklet(&thread, |event| match event.action.kind {
        ActionKind::WorkletStarted => phase.set(event, "Ready".into()),
        ActionKind::WorkletProgress => {
            meter.set(event, event.action.value.parse().unwrap_or_default());
        }
        ActionKind::WorkletSucceeded => {
            meter.set(event, 100);
            phase.set(event, "Ready".into());
            value.set(event, event.action.value.clone());
        }
        ActionKind::WorkletCancelled => {
            phase.set(event, "Ready".into());
            value.set(event, "Cancelled".into());
        }
        ActionKind::WorkletStopped => phase.set(event, "Stopped".into()),
        ActionKind::WorkletFailed => {
            phase.set(event, "Failed".into());
            value.set(event, event.action.value.clone());
        }
        _ => {}
    });
    let busy = use_derived(|| matches!(phase.get().as_str(), "Running" | "Cancelling"));
    let exists = phase.get() != "Stopped";
    let controls = view! {
        <Row class="flex-row gap-2 items-center">
            {button("Create thread", spawn, true).enabled(!exists)}
            {button("Run calculation", run, true).enabled(exists && !busy)}
            {button("Cancel", cancel, false).enabled(busy)}
            {button("Stop thread", stop, false).enabled(exists)}
        </Row>
    };
    #[cfg(debug_assertions)]
    let controls =
        controls.child(button("Run long calculation", long, false).enabled(exists && !busy));
    view! {
        <Column class="gap-4 p-5 rounded-xl bg-surface border-border">
            {title("Named background thread", 20.0)}
            {caption("Schedule a sample calculation and use the UI while progress arrives on the main thread.")}
            {controls}
            {label(format!("{}   ·   {}%", phase.get(), meter.get()), 15.0, Positive)}
            {label(value.get(), 14.0, Muted)}
            <Pressable action={press} key={press} class="p-3 rounded-lg bg-field hover:bg-accent-soft ripple">
                {label(format!("UI remains interactive   ·   {} presses", taps.get()), 15.0, Text)}
            </Pressable>
        </Column>
    }
}
