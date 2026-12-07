use super::Style;

// docs:imports
use ffcrate::{Button, ColorRole, Node, Theme, component, hooks::Scope, view};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let dark = use_state(|| false);
    let toggle = on_press(|e| dark.update(e, |value| !value));
    let theme = if *dark.get() {
        Theme::Dark
    } else {
        Theme::Light
    };
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            Node::column()
                .theme(theme)
                .padding(15.0)
                .gap(9.0)
                .radius(10.0)
                .background_role(ColorRole::Surface)
                .child(
                    Node::label()
                        .text("Project ready")
                        .color_role(ColorRole::Positive),
                )
                .child(Button::new(toggle, toggle, "Switch panel theme"))
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Column theme={theme} padding={15.0} gap={9.0} radius={10.0}
                        background_role={ColorRole::Surface}>
                    <Text text="Project ready" color_role={ColorRole::Positive}/>
                    <Button key={toggle} action={toggle} label="Switch panel theme"/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! {
                <Column theme={theme} class="p-3 gap-2 bg-accent rounded-lg">
                    <Text class="text-on-accent" text="Accent color role"/>
                    <Button key={toggle} action={toggle} label="Light / dark"/>
                </Column>
            }
            // docs:end
        }
    }
}
