use ffcrate::{ActionKind, ColorRole, Node, component, hooks::Scope, routing::LayoutMatch};

use crate::file_layout_demo::{HOME, REPORTS, activity, link};

#[component]
pub(super) fn layout(cx: &mut Scope<'_>, _route: LayoutMatch<'_>, slot: Node) -> Node {
    let draft = use_state(String::new);
    let edit = on(ActionKind::Change, |event| {
        draft.set(event, event.action.value.clone());
    });
    let home = link(cx, HOME, "Workspace");
    let reports = link(cx, REPORTS, "Reports");

    Node::column()
        .gap(9.0)
        .padding(12.0)
        .radius(12.0)
        .background_role(ColorRole::Surface)
        .child(
            Node::heading(2)
                .text("Workspace · shared layout")
                .bold(true),
        )
        .child(
            Node::input()
                .key(edit)
                .action(edit)
                .accessible_name("Workspace draft")
                .placeholder("Workspace draft")
                .text(draft.get().as_str()),
        )
        .child(activity(cx, "Workspace log", "Workspace entry", 104.0))
        .child(Node::row().gap(6.0).children([home, reports]))
        .child(slot)
}
