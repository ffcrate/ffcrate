use crate::orders::{filter_button, matching_orders, open_only, results, title};
use ffcrate::{Action, ActionKind, Field, Model, Node, View, WindowCommand, component, hooks::Scope};

pub(crate) const ROOT: u64 = 100;

// docs:search
#[component]
fn search(cx: &mut Scope<'_>, only_open: bool, can_open: bool) -> Node {
    let query = use_state(String::new);
    let search = on(ActionKind::Change, |event| {
        query.set(event, event.action.value.clone());
    });
    let entries = matching_orders(only_open, query.get());

    Node::column()
        .gap(10.0)
        .child(title())
        .child(Field::new(search, search, "Search orders").value(query.get()))
        .child(filter_button(only_open))
        .child(results(&entries, can_open))
}
// docs:end

// docs:scope
pub(crate) fn screen(model: &Model, view: &View, key: u64, can_open: bool) -> Node {
    let only_open = open_only(model, view.window);
    Scope::render(model, view, key, |cx| search(cx, only_open, can_open))
}

pub(crate) fn dispatch(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
    key: u64,
    can_open: bool,
) -> bool {
    let only_open = open_only(model, action.window);
    Scope::dispatch(model, action, commands, key, |cx| {
        search(cx, only_open, can_open)
    })
}
// docs:end
