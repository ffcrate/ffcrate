use super::Style;

// docs:imports
use ffcrate::{
    Animate, Button, ColorRole, Easing, Node, Transition, component, hooks::Scope, view,
};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let open = use_state(|| false);
    let toggle = on_press(|e| open.update(e, |value| !value));
    let width = if *open.get() { 210.0 } else { 42.0 };
    let motion = Transition::new(Animate::Width, 260).easing(Easing::EaseInOut);
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            Node::column()
                .align(ffcrate::Align::Start)
                .gap(12.0)
                .child(
                    Node::spacer()
                        .key(31)
                        .width(width)
                        .height(40.0)
                        .radius(8.0)
                        .background_role(ColorRole::Accent)
                        .transition(motion),
                )
                .child(Button::new(toggle, toggle, "Expand / collapse"))
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Column align={ffcrate::Align::Start} gap={12.0}>
                    <Spacer key={31} width={width} height={40.0} radius={8.0}
                            background_role={ColorRole::Accent} transition={motion}/>
                    <Button key={toggle} action={toggle} label="Expand / collapse"/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! {
                <Column align={ffcrate::Align::Start} gap={8.0}>
                    <Spacer key={31} width={width} height={22.0} class="bg-accent rounded-lg"
                            transition={motion}/>
                    <Button key={toggle} action={toggle} label="Change width"/>
                </Column>
            }
            // docs:end
        }
    }
}
