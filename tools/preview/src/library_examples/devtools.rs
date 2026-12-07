use super::Style;

// docs:imports
use ffcrate::{Button, ColorRole, Node, component, hooks::Scope, view, web::Dom};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let count = use_state(|| 0_u32);
    let next = on_press(|e| {
        count.update(e, |value| value.saturating_add(1))
    });
    let current = *count.get();
    use_debug_value(|| current.to_string());
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            let row = |value| Node::label().key(22).text(format!("Actions: {value}"));
            let old = Dom::new(&row(current.saturating_sub(1)));
            let patch = Dom::new(&row(current)).patches(&old);
            let button = Button::new(next, next, "Update one node");
            Node::column()
                .gap(9.0)
                .child(row(current))
                .child(button)
                .child(
                    Node::label()
                        .wrap(true)
                        .text(patch)
                        .color_role(ColorRole::Secondary),
                )
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            let row = |value| view! { <Text key={22} text={format!("Actions: {value}")}/> };
            let previous = Dom::new(&row(current.saturating_sub(1)));
            let patch = Dom::new(&row(current)).patches(&previous);
            view! {
                <Column gap={9.0}>
                    {row(current)}
                    <Button key={next} action={next} label="Update one node"/>
                    <Text wrap={true} text={patch} color_role={ColorRole::Secondary}/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            let row = |value| view! { <Text key={22} text={format!("Actions: {value}")}/> };
            let previous = Dom::new(&row(current.saturating_sub(1)));
            let patch = Dom::new(&row(current)).patches(&previous);
            view! {
                <Column gap={8.0}>
                    {row(current)}
                    <Button key={next} action={next} label="Update one node"/>
                    <Text wrap={true} text={patch}/>
                </Column>
            }
            // docs:end
        }
    }
}
