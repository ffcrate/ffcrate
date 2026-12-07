use super::Style;

// docs:imports
use ffcrate::{Node, classes, component, hooks::Scope, view};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let ready = use_state(|| false);
    let toggle = on_press(|e| ready.update(e, |value| !value));
    let (rules, text) = if *ready.get() {
        (classes!("bg-accent text-on-accent"), "Report is ready")
    } else {
        (classes!("bg-control text-primary"), "Draft report")
    };
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            Node::pressable()
                .key(toggle)
                .action(toggle)
                .classes(classes!("p-3 rounded-lg"))
                .child(
                    Node::label()
                        .text(text)
                        .classes(rules)
                        .padding(12.0)
                        .radius(8.0),
                )
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Pressable key={toggle} action={toggle} class="p-3 rounded-lg">
                    <Text text={text} class={rules} padding={12.0} radius={8.0}/>
                </Pressable>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! {
                <Pressable key={toggle} action={toggle} class="p-3 rounded-lg ripple">
                    <Text text={text} class={rules} padding={8.0} radius={6.0}/>
                </Pressable>
            }
            // docs:end
        }
    }
}
