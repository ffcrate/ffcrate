use ffcrate::{Action, ActionKind, Align, ColorRole, Edges, FlexWrap, Model, Node, Semantic, View};

use crate::{
    Muted, Surface, button, caption,
    catalog::{Section, Story},
    field, label, title,
};

const QUERY: u64 = 210_001;
const RESULT: u64 = 210_002;
const DOCS: u64 = 210_003;
const CHECKS: u64 = 210_004;
const CONTROLS: u64 = 210_005;

fn query_key(window: u64) -> String {
    format!("workbench:query:{window}")
}
fn pane_key(window: u64) -> String {
    format!("workbench:pane:{window}")
}
fn controls_key(window: u64) -> String {
    format!("workbench:controls:{window}")
}

pub(super) fn new_story(model: &mut Model, window: u64) {
    model.set(pane_key(window), "");
    model.set(controls_key(window), "");
}

pub(super) fn search(model: &Model, window: u64) -> Node {
    field(
        model.get(&query_key(window)),
        "Find a story",
        QUERY,
        QUERY,
        false,
    )
    .accessible_name("Find a story")
}

pub(super) fn matches(model: &Model, window: u64, story: &Story, route: &str) -> bool {
    let query = model.get(&query_key(window)).trim().to_ascii_lowercase();
    if query.is_empty() {
        return true;
    }
    let haystack = format!(
        "{} {} {} {}",
        story.label,
        story.title,
        route,
        Section::of(route).label()
    )
    .to_ascii_lowercase();
    query.split_whitespace().all(|word| haystack.contains(word))
}

pub(super) fn section_title(section: Section) -> Node {
    label(section.label(), 11.0, Muted)
        .bold(true)
        .semantic(Semantic::Heading(2))
}

pub(super) fn libraries(path: &str) -> Option<Node> {
    let packages = crate::catalog::used_libraries(path);
    if packages.is_empty() {
        return None;
    }
    Some(
        Node::column()
            .gap(4.0)
            .child(label("Libraries used", 11.0, Muted).bold(true))
            .child(
                Node::row()
                    .gap(6.0)
                    .flex_wrap(FlexWrap::Wrap)
                    .children(packages.iter().map(|name| {
                        label(*name, 12.0, ColorRole::Secondary)
                            .padding_xy(6.0, 3.0)
                            .radius(5.0)
                            .background_role(ColorRole::Control)
                    })),
            ),
    )
}

pub(super) fn toolbar(model: &Model, window: u64, path: &str) -> Node {
    let pane = model.get(&pane_key(window));
    Node::row()
        .gap(6.0)
        .align(Align::Center)
        .flex_wrap(FlexWrap::Wrap)
        .children([
            button("Canvas", RESULT, pane.is_empty()),
            button("Docs", DOCS, pane == "docs"),
            button("Checks", CHECKS, pane == "checks"),
        ])
        .children(crate::components::control_slug(path).map(|_| {
            button(
                "Controls",
                CONTROLS,
                model.get(&controls_key(window)) != "hidden",
            )
        }))
}

pub(super) fn desktop_controls(model: &Model, view: &View, path: &str) -> Option<Node> {
    let slug = crate::components::control_slug(path)?;
    if model.get(&controls_key(view.window)) == "hidden" {
        return None;
    }
    Some(
        Node::scroll_view()
            .key(210_048)
            .width(300.0)
            .flex_shrink(0.0)
            .gap(10.0)
            .background_role(ColorRole::Sidebar)
            .content_padding(Edges::all(14.0))
            .child(crate::components::controls(model, view, slug)),
    )
}

pub(super) fn notes(model: &Model, window: u64, story: &Story, route: &str) -> Option<Node> {
    let (heading, detail) = match model.get(&pane_key(window)) {
        "docs" => (
            "Story details",
            format!(
                "{} · {}\n{}",
                Section::of(route).label(),
                route,
                story.summary
            ),
        ),
        "checks" => (
            "Verify this story",
            format!(
                "Inspect the live view in DevTools. Use the story route `{route}` in a local agent scenario to record input, assertions and a screenshot."
            ),
        ),
        _ => return None,
    };
    Some(
        Node::column()
            .gap(6.0)
            .padding_edges(Edges::all(12.0))
            .radius(9.0)
            .background_role(Surface)
            .child(title(heading, 15.0))
            .child(caption(&detail)),
    )
}

pub(super) fn update(model: &mut Model, action: &Action) -> bool {
    match (action.id, action.kind) {
        (QUERY, ActionKind::Change) => {
            model.set(
                &query_key(action.window),
                action.value.chars().take(120).collect::<String>(),
            );
        }
        (RESULT | DOCS | CHECKS, ActionKind::Press) => {
            let pane = match action.id {
                DOCS => "docs",
                CHECKS => "checks",
                _ => "",
            };
            model.set(&pane_key(action.window), pane);
        }
        (CONTROLS, ActionKind::Press) => {
            let key = controls_key(action.window);
            let next = if model.get(&key) == "hidden" {
                ""
            } else {
                "hidden"
            };
            model.set(key, next);
        }
        _ => return false,
    }
    true
}
