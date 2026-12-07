use ffcrate::{ActionKind, Node, hooks::Scope, routing::LayoutMatch};

pub(super) fn layout(cx: &mut Scope<'_>, route: LayoutMatch<'_>, outlet: Node) -> Node {
    assert!(route.param("team").is_none());
    super::ROOT_BUILDS.set(super::ROOT_BUILDS.get() + 1);
    let draft = cx.use_state("draft", String::new);
    let edit = cx.on("edit", ActionKind::Change, |event| {
        draft.set(event, event.action.value.clone());
    });
    super::ROOT_ACTION.set(edit);
    Node::column()
        .child(
            Node::input()
                .key(edit)
                .action(edit)
                .placeholder("Root draft")
                .text(draft.get().as_str()),
        )
        .child(outlet)
}
