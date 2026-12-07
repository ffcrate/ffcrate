use super::Style;

// docs:imports
use ffcrate::{ActionKind, Button, Field, Node, component, hooks::Scope, view};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let revision = use_state(|| 1_u32);
    let draft = use_state(|| String::from("Project Atlas"));
    let replace = on_press(|e| {
        revision.update(e, |value| if *value == 1 { 2 } else { 1 })
    });
    let edit = on(ActionKind::Change, |e| {
        draft.set(e, e.action.value.clone())
    });
    let caption = if *revision.get() == 1 {
        "Comment · v1"
    } else {
        "Project note · v2"
    };
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            let field = Field::new(41, edit, caption).value(draft.get().as_str());
            let button = Button::new(replace, replace, "Switch view version");
            Node::column().gap(9.0).child(field).child(button).child(
                Node::label()
                    .wrap(true)
                    .text("The draft keeps its state under key 41."),
            )
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Column gap={9.0}>
                    <Field key={41} action={edit} label={caption} value={draft.get().as_str()}/>
                    <Button key={replace} action={replace} label="Switch view version"/>
                    <Text wrap={true} text="The draft keeps its state under key 41."/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! { <Column gap={8.0}>
                <Field key={41} action={edit} label={caption} value={draft.get().as_str()}/>
                <Button key={replace} action={replace} label="Switch view version"/>
            </Column> }
            // docs:end
        }
    }
}
