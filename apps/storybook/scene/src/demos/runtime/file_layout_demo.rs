use ffcrate::{ColorRole, Edges, Model, Node, ScrollEdgeFade, hooks::Scope};

pub(crate) const HOME: &str = "/file-layouts/";
pub(crate) const REPORTS: &str = "/file-layouts/reports/";
pub(crate) const DETAIL: &str = "/file-layouts/reports/detail/";

fn path_key(window: u64) -> String {
    format!("file-layout-demo:{window}:path")
}

pub(crate) fn path(model: &Model, window: u64) -> &str {
    match model.get(&path_key(window)) {
        REPORTS => REPORTS,
        DETAIL => DETAIL,
        _ => HOME,
    }
}

pub(crate) fn link(cx: &mut Scope<'_>, path: &'static str, label: &str) -> Node {
    let open = cx.on_press(path, move |event| {
        event.model.set(path_key(event.action.window), path);
    });
    let base = cx.model().get("storybook:base").trim_end_matches('/');
    Node::link()
        .key(open)
        .action(open)
        .href(format!("{base}{path}"))
        .padding_xy(11.0, 7.0)
        .radius(7.0)
        .background_role(ColorRole::Control)
        .child(label)
}

pub(crate) fn activity(cx: &Scope<'_>, title: &str, item: &str, height: f32) -> Node {
    Node::scroll_view()
        .key(cx.action(title))
        .accessible_name(title)
        .height(height)
        .gap(4.0)
        .content_padding(Edges::all(8.0))
        .scroll_edge_fade(ScrollEdgeFade::new(14.0))
        .radius(8.0)
        .background_role(ColorRole::Background)
        .children((1..=28).map(|index| {
            Node::label()
                .text(format!("{item} {index:02}"))
                .height(22.0)
                .color_role(ColorRole::Secondary)
        }))
}
