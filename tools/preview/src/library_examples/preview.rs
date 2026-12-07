use super::Style;

// docs:imports
use ffcrate::{Button, Node, component, hooks::Scope, view};
use ffcrate_preview::{Device, Orientation};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let landscape = use_state(|| false);
    let rotate = on_press(|e| landscape.update(e, |value| !value));
    let orientation = if *landscape.get() {
        Orientation::Landscape
    } else {
        Orientation::Portrait
    };
    let viewport = Device::Ios.viewport(orientation);
    let work = viewport.content();
    let size = format!("iOS: {} × {} px", viewport.size.width, viewport.size.height);
    let area = format!("Content area: {} × {} px", work.width, work.height);
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            Node::column()
                .gap(8.0)
                .child(Node::label().text(size).bold(true))
                .child(Node::label().text(area))
                .child(Button::new(rotate, rotate, "Change orientation"))
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Column gap={8.0}>
                    <Text text={size} bold={true}/>
                    <Text text={area}/>
                    <Button key={rotate} action={rotate} label="Change orientation"/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! { <Button key={rotate} action={rotate} label={area}/> }
            // docs:end
        }
    }
}
