use super::Style;

// docs:imports
use ffcrate::{
    ActionKind, Align, Button, ColorRole, GlobalId, Layer, Node, Placement, Portal, component,
    hooks::Scope, view,
};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let draft = use_state(String::new);
    let floating = use_state(|| false);
    let move_it = on_press(|e| floating.update(e, |value| !value));
    let edit = on(ActionKind::Change, |e| {
        draft.set(e, e.action.value.clone())
    });
    let layer = (*floating.get()).then(|| Layer::anchored(move_it, Placement::Below));
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            let editor = Node::input()
                .key(edit)
                .action(edit)
                .width(212.0)
                .text(draft.get().as_str())
                .placeholder("Write a note")
                .background_role(ColorRole::Field)
                .border_role(ColorRole::Border)
                .radius(6.0);
            let portal = Portal::new(GlobalId::new(16), editor).layer(layer);
            Node::column()
                .align(Align::Start)
                .gap(9.0)
                .child(Button::new(move_it, move_it, "Move draft"))
                .child(portal)
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            view! {
                <Column gap={9.0} align={Align::Start}>
                    <Button key={move_it} action={move_it} label="Move draft"/>
                    <Portal id={GlobalId::new(16)} layer={layer}>
                        <Input key={edit} action={edit} width={212.0} text={draft.get().as_str()}
                               placeholder="Write a note" background_role={ColorRole::Field}
                               border_role={ColorRole::Border} radius={6.0}/>
                    </Portal>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            view! {
                <Column gap={8.0} align={Align::Start}>
                    <Button key={move_it} action={move_it} label="Inline / portal"/>
                    <Portal id={GlobalId::new(16)} layer={layer}>
                        <Input key={edit} action={edit} width={212.0} text={draft.get().as_str()}
                               placeholder="Write a note" background_role={ColorRole::Field}
                               border_role={ColorRole::Border} radius={6.0}/>
                    </Portal>
                </Column>
            }
            // docs:end
        }
    }
}
