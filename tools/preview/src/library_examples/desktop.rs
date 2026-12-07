use super::Style;

// docs:imports
use ffcrate::{
    Button, ColorRole, Dialog, GlobalId, Node, WindowSpec, component, hooks::Scope, view,
};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let presented = use_state(|| false);
    let toggle = on_press(|e| presented.update(e, |value| !value));
    let spec = WindowSpec::new("Project inspector", "inspector", 520, 370).custom_chrome(true);
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            let window = if *presented.get() {
                Dialog::new(
                    GlobalId::new(36),
                    spec.title,
                    Node::label().text(format!(
                        "{} × {} · /{}",
                        spec.width, spec.height, spec.route
                    )),
                )
                .on_dismiss(toggle)
                .into()
            } else {
                Node::spacer()
            };
            Node::column()
                .gap(9.0)
                .child(
                    Node::label()
                        .text("Secondary window route: inspector")
                        .wrap(true),
                )
                .child(Button::new(toggle, toggle, "Show window"))
                .child(window)
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            let window = if *presented.get() {
                view! {
                    <Dialog id={GlobalId::new(36)} title={spec.title} on_dismiss={toggle}>
                        <Text text={format!("{} × {} · /{}", spec.width, spec.height, spec.route)}/>
                    </Dialog>
                }
            } else {
                view! { <Spacer/> }
            };
            view! {
                <Column gap={9.0}>
                    <Text text="Secondary window route: inspector" wrap={true}/>
                    <Button key={toggle} action={toggle} label="Show window"/>
                    {window}
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            let window = if *presented.get() {
                view! {
                    <Dialog id={GlobalId::new(36)} title={spec.title} on_dismiss={toggle}>
                        <Text text={format!("{} × {} · /{}", spec.width, spec.height, spec.route)}/>
                    </Dialog>
                }
            } else {
                view! { <Spacer/> }
            };
            view! {
                <Column background_role={ColorRole::Surface} padding={9.0}>
                    <Button key={toggle} action={toggle} label="WindowSpec preview"/>
                    {window}
                </Column>
            }
            // docs:end
        }
    }
}
