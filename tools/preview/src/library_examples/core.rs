use super::Style;

// docs:imports
use ffcrate::{Button, Node, component, hooks::Scope, view};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let advance = on_press(|event| {
        let count = event.model.number("count").saturating_add(1);
        event.model.set("count", count.to_string());
    });
    let count = cx.model().number("count");
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            Node::column()
                .gap(12.0)
                .child(
                    Node::label()
                        .font_size(20.0)
                        .bold(true)
                        .text(format!("Completed tasks: {count}")),
                )
                .child(Button::new(advance, advance, "Complete task"))
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Column gap={12.0}>
                    <Text font_size={20.0} bold={true} text={format!("Completed tasks: {count}")}/>
                    <Button key={advance} action={advance} label="Complete task"/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! { <Button key={advance} action={advance} label={format!("Add item · {count}")}/> }
            // docs:end
        }
    }
}
