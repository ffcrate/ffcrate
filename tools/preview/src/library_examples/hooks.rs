use super::Style;

// docs:imports
use ffcrate::{Button, Node, component, hooks::Scope, view};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let items = use_state(|| 120_u32);
    let add = on_press(|e| items.update(e, |n| n.saturating_add(40)));
    let total = *items.get();
    let groups = use_memo(total, || total / 40);
    let status = format!("{total} items · {groups} groups");
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            Node::column()
                .gap(10.0)
                .child(Node::label().text(status))
                .child(Button::new(add, add, "Add 40 items"))
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Column gap={10.0}>
                    <Text text={status}/>
                    <Button key={add} action={add} label="Add 40 items"/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! { <Button key={add} action={add} label={status}/> }
            // docs:end
        }
    }
}
