use super::Style;

// docs:imports
use ffcrate::{Button, ColorRole, Node, component, hooks::Scope, view};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let checked = use_state(|| false);
    let check = on_press(|e| checked.update(e, |value| !value));
    let mirrors = [
        ("Primary", None),
        ("Mirror 1", Some([1, 3, 0])),
        ("Mirror 2", Some([1, 10, 0])),
    ];
    let installed = [1, 2, 0];
    let result = mirrors
        .iter()
        .filter_map(|(name, version)| version.filter(|v| *v > installed).map(|v| (name, v)))
        .max_by_key(|(_, version)| *version);
    let status = match result {
        Some((mirror, [major, minor, patch])) if *checked.get() => {
            format!("{major}.{minor}.{patch} · {mirror}")
        }
        _ => String::from("Installed 1.2.0"),
    };
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            Node::column()
                .gap(8.0)
                .child(Node::label().text(status).color_role(ColorRole::Positive))
                .child(
                    Node::label()
                        .wrap(true)
                        .text("Primary source unavailable · two mirrors"),
                )
                .child(Button::new(check, check, "Compare versions"))
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Column gap={8.0}>
                    <Text text={status} color_role={ColorRole::Positive}/>
                    <Text wrap={true} text="Primary source unavailable · two mirrors"/>
                    <Button key={check} action={check} label="Compare versions"/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! {
                <Column gap={8.0}>
                    <Text text={status}/>
                    <Button key={check} action={check} label="Check fixture"/>
                </Column>
            }
            // docs:end
        }
    }
}
