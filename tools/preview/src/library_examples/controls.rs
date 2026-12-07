use super::Style;

// docs:imports
use ffcrate::{CheckState, Checkbox, Node, component, hooks::Scope, view};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let done = use_state(|| false);
    let toggle = on_press(|e| done.update(e, |value| !value));
    let checked = *done.get();
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            Node::column()
                .gap(9.0)
                .child(Checkbox::new(toggle, toggle, "Verify item count", checked))
                .child(Checkbox::new(
                    12,
                    0,
                    "Part of the operations are ready.",
                    CheckState::Mixed,
                ))
                .child(Checkbox::new(13, 0, "Project complete", true).enabled(false))
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Column gap={9.0}>
                    <Checkbox key={toggle} action={toggle} label="Verify item count" state={checked}/>
                    <Checkbox key={12} action={0} label="Part of the operations are ready." state={CheckState::Mixed}/>
                    <Checkbox key={13} action={0} label="Project complete" state={true} enabled={false}/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! {
                <Column gap={9.0}>
                    <Checkbox key={toggle} action={toggle} label="Draft reviewed" state={checked}/>
                    <Text text={if checked { "Ready to submit" } else { "Awaiting review" }}/>
                </Column>
            }
            // docs:end
        }
    }
}
