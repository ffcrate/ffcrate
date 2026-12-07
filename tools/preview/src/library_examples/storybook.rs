use super::Style;

// docs:imports
use ffcrate::{Button, Node, component, hooks::Scope, view};
use ffcrate_gallery_scene::catalog::{Availability, Platform, Story};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let web = use_state(|| true);
    let switch = on_press(|e| web.update(e, |value| !value));
    let host = if *web.get() {
        Platform::Web
    } else {
        Platform::Desktop
    };
    let status = Story::new(
        90,
        "Project",
        "Project",
        "Project status",
        Availability::Shared,
        |_| Vec::new(),
    );
    let windows = Story::new(
        91,
        "Windows",
        "Windows",
        "Window controls",
        Availability::Native,
        |_| Vec::new(),
    );
    let entries = [status, windows]
        .into_iter()
        .filter(|story| story.available(host));
    let label = if *web.get() {
        "Host: Web"
    } else {
        "Host: Desktop"
    };
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            let entries = Node::column()
                .gap(8.0)
                .children(entries.map(|story| Node::label().text(story.title)));
            Node::column()
                .gap(8.0)
                .child(Node::label().text("Stories for the selected host").bold(true))
                .child(entries)
                .child(Button::new(switch, switch, label))
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            let rows: Vec<_> = entries.map(|story| view! { <Text text={story.title} /> }).collect();
            view! {
                <View class="gap-2">
                    <Text class="font-bold" text="Stories for the selected host" />
                    <View class="gap-2">{rows}</View>
                    <Button key={switch} action={switch} label={label}/>
                </View>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            let rows: Vec<_> = entries.map(|story| view! { <Text text={story.title} /> }).collect();
            view! {
                <View class="gap-2">
                    <Button key={switch} action={switch} label={label}/>
                    <View class="gap-2">{rows}</View>
                </View>
            }
            // docs:end
        }
    }
}
