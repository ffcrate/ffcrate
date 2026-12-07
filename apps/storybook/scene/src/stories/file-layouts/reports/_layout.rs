use ffcrate::{ColorRole, Node, component, hooks::Scope, routing::LayoutMatch};

use crate::file_layout_demo::{DETAIL, REPORTS, activity, link};

#[component]
pub(super) fn layout(cx: &mut Scope<'_>, _route: LayoutMatch<'_>, slot: Node) -> Node {
    let reviews = use_state(|| 0_u32);
    let mark = on_press(|event| {
        reviews.update(event, |count| count.saturating_add(1));
    });
    let summary = link(cx, REPORTS, "Summary");
    let detail = link(cx, DETAIL, "Details");

    Node::column()
        .gap(8.0)
        .padding(11.0)
        .radius(9.0)
        .border_role(ColorRole::Border)
        .child(Node::heading(3).text("Reports · nested layout").bold(true))
        .child(crate::portable::control(
            &format!("Reviews: {}", reviews.get()),
            mark,
            false,
        ))
        .child(activity(cx, "Report log", "Report entry", 94.0))
        .child(Node::row().gap(6.0).children([summary, detail]))
        .child(slot)
}
