use super::Style;

// docs:imports
use ffcrate::{ActionKind, ColorRole, Field, Node, component, hooks::Scope, view, web::Dom};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let title = use_state(|| String::from("Design & review"));
    let change = on(ActionKind::Change, |e| {
        title.set(e, e.action.value.clone())
    });
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            let input = Field::new(change, change, "Heading").value(title.get().as_str());
            let page = Node::heading(2).text(title.get().as_str());
            let html = Dom::new(&page).html();
            Node::column().gap(10.0).child(input).child(page).child(
                Node::label()
                    .wrap(true)
                    .text(html)
                    .color_role(ColorRole::Secondary),
            )
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            let page = view! { <Heading level={2} text={title.get().as_str()}/> };
            let html = Dom::new(&page).html();
            view! {
                <Column gap={10.0}>
                    <Field key={change} action={change} label="Heading" value={title.get().as_str()}/>
                    {page}
                    <Text wrap={true} text={html} color_role={ColorRole::Secondary}/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            let page = view! { <Heading level={2} text={title.get().as_str()}/> };
            let html = Dom::new(&page).html();
            view! {
                <Column gap={8.0}>
                    <Field key={change} action={change} label="Heading" value={title.get().as_str()}/>
                    <Text wrap={true} text={html}/>
                </Column>
            }
            // docs:end
        }
    }
}
