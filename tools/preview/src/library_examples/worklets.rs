use super::Style;

// docs:imports
use ffcrate::{ActionKind, Button, Node, component, hooks::Scope, view};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let job = use_worklet(1);
    let progress = use_state(|| String::from("Ready to start"));
    let running = use_state(|| false);
    let start = on_press(|e| {
        running.set(e, true);
        progress.set(e, String::from("Starting…"));
        job.spawn(e);
        job.run(e, "4");
    });
    cx.on_worklet(&job, |e| {
        let kind = e.action.kind;
        if !e.action.value.is_empty() {
            progress.set(e, e.action.value.clone());
        }
        if kind != ActionKind::WorkletStarted && kind != ActionKind::WorkletProgress {
            running.set(e, false);
        }
    });
    let status = progress.get().as_str();
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            let run = Button::new(start, start, "Count items in the background").enabled(!*running.get());
            Node::column()
                .gap(10.0)
                .child(Node::label().text(status).wrap(true))
                .child(run)
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Column gap={10.0}>
                    <Text text={status} wrap={true}/>
                    <Button key={start} action={start} label="Count items in the background" enabled={!*running.get()}/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! {
                <Column gap={6.0}>
                    <Button key={start} action={start} label="Count items in the background" enabled={!*running.get()}/>
                    <Text text={status} wrap={true}/>
                </Column>
            }
            // docs:end
        }
    }
}
