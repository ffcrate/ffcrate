use super::Style;

// docs:imports
use ffcrate::{Align, Button, ColorRole, IconSize, Node, component, hooks::Scope, view};
use ffcrate_gallery_scene::ControlIcon;
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let confirmed = use_state(|| false);
    let toggle = on_press(|e| confirmed.update(e, |value| !value));
    let (glyph, color) = if *confirmed.get() {
        (ControlIcon::Checkmark, ColorRole::Positive)
    } else {
        (ControlIcon::Moon, ColorRole::Accent)
    };
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            Node::column()
                .align(Align::Center)
                .gap(8.0)
                .child(Node::icon(glyph).icon_size(IconSize::L).color_role(color))
                .child(Button::new(toggle, toggle, "Change glyph"))
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Column align={Align::Center} gap={8.0}>
                    <Icon glyph={glyph} icon_size={IconSize::L} color_role={color}/>
                    <Button key={toggle} action={toggle} label="Change glyph"/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! {
                <Button key={toggle} action={toggle} label="Glyph from TTF"
                        leading={<Icon glyph={glyph} color_role={color}/>}/>
            }
            // docs:end
        }
    }
}
