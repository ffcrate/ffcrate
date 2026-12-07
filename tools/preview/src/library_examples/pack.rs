use super::Style;

// docs:imports
use ffcrate::{Button, ColorRole, Node, component, hooks::Scope, view};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let format = use_state(|| 0_usize);
    let change = on_press(|e| format.update(e, |i| (i + 1) % 3));
    let (name, files) = [
        ("Portable", "Application and assets"),
        ("Online", "Installer and mirror URLs"),
        ("Offline", "Installer, index and signed package"),
    ][*format.get()];
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            let contents = Node::label()
                .wrap(true)
                .text(files)
                .color_role(ColorRole::Secondary);
            Node::column()
                .gap(8.0)
                .child(Node::label().text(name).bold(true))
                .child(contents)
                .child(Button::new(change, change, "Next format"))
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Column gap={8.0}>
                    <Text text={name} bold={true}/>
                    <Text text={files} wrap={true} color_role={ColorRole::Secondary}/>
                    <Button key={change} action={change} label="Next format"/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! {
                <Column gap={8.0}>
                    <Button key={change} action={change} label={name}/>
                    <Text text={files} wrap={true} color_role={ColorRole::Secondary}/>
                </Column>
            }
            // docs:end
        }
    }
}
