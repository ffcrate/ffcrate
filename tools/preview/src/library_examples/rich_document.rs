use super::Style;

// docs:imports
use ffcrate::{ActionKind, Field, Node, RichDocument, component, hooks::Scope, view};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let source = use_state(|| String::from("**Ready** for review."));
    let edit = on(ActionKind::Change, |e| {
        source.set(e, e.action.value.clone())
    });
    let document = RichDocument::from_markdown(source.get());
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            let input = Field::new(edit, edit, "Markdown")
                .multiline()
                .value(source.get().as_str());
            Node::column()
                .gap(11.0)
                .child(input)
                .child(Node::label().wrap(true).document(document))
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Column gap={11.0}>
                    <Field key={edit} action={edit} label="Markdown" multiline value={source.get().as_str()}/>
                    <Text wrap={true} document={document}/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! {
                <Column gap={8.0}>
                    <Field key={edit} action={edit} label="Markdown" multiline value={source.get().as_str()}/>
                    <Text wrap={true} text={document.plain_text()}/>
                </Column>
            }
            // docs:end
        }
    }
}
