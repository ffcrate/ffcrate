use ffcrate::{
    Action, ActionKind, Align, Basis, ColorRole, Edges, FlexWrap, GlobalId, Model, Node, Scene,
    ScrollEdgeFade, Size, View, WindowCommand,
};
use ffcrate_bottom_sheet::{BottomSheet, Detent, State};

use super::workbench;
use crate::{
    Background, Gallery, Muted, appearance, button, caption, catalog, components, label, title,
};
use catalog::{Platform, StoryView};

const PICK_STORY: u64 = 200_000;
#[cfg(debug_assertions)]
pub const PLATFORM_CHECK: u64 = 201_001;
#[cfg(debug_assertions)]
pub const BACKGROUND_CHECK: u64 = 201_002;
const SHOW_STORIES: u64 = 201_003;
const SHOW_CONTROLS: u64 = 201_004;
const SHOW_DETAILS: u64 = 201_005;
const WORKBENCH_ID: GlobalId = GlobalId::new(201_010);
const WORKBENCH_ACTION: u64 = 201_011;
const DETENTS: &[Detent] = &[Detent::Fraction(0.60), Detent::Fraction(0.91)];

#[derive(Default)]
pub struct MobileGallery;

pub(crate) fn is_mobile(model: &Model) -> bool {
    model.get("storybook.platform") == "mobile"
}

pub(crate) fn close_workbench(model: &mut Model, window: u64) {
    if State::load(model, window, WORKBENCH_ID).index().is_some() {
        State::default().store(model, window, WORKBENCH_ID);
    }
}

fn pane_key(window: u64) -> String {
    format!("mobile:workbench:{window}")
}

fn sheet() -> BottomSheet<'static> {
    BottomSheet::new(WORKBENCH_ID, WORKBENCH_ACTION, "Storybook tools", DETENTS).sequential(true)
}

fn geometry(model: &Model, window: u64) -> (Size, Edges) {
    model
        .viewport(window)
        .map_or((Size::new(390.0, 780.0), Edges::default()), |viewport| {
            (
                viewport.dimensions.root().into(),
                viewport.safe_area().insets().into(),
            )
        })
}

fn stories(
    model: &Model,
    window: u64,
    selected: usize,
    all: &[&ffcrate::routing::Route<catalog::Story>],
) -> Vec<Node> {
    let mut list = Vec::new();
    for section in catalog::Section::ALL {
        let mut group = all
            .iter()
            .enumerate()
            .filter(|(_, story)| {
                catalog::Section::of(story.pattern) == section
                    && story.page.available(Platform::Mobile)
                    && workbench::matches(model, window, &story.page, story.pattern)
            })
            .peekable();
        if group.peek().is_none() {
            continue;
        }
        list.push(workbench::section_title(section));
        let mut current = "";
        for (index, route) in group {
            if let Some(component) = components::from_path(route.pattern)
                && current != component.group
            {
                current = component.group;
                list.push(label(current, 12.0, Muted).bold(true));
            }
            list.push(button(
                route.page.label,
                PICK_STORY + index as u64,
                selected == index,
            ));
        }
    }
    if list.is_empty() {
        list.push(caption("No stories match your search."));
    }
    list
}

fn toolbox(
    model: &Model,
    view: &View,
    path: &str,
    story: &catalog::Story,
    selected: usize,
    all: &[&ffcrate::routing::Route<catalog::Story>],
) -> Option<Node> {
    let state = State::load(model, view.window, WORKBENCH_ID);
    state.index()?;
    let sheet = sheet();
    let pane = model.get(&pane_key(view.window));
    let control = components::control_slug(path);
    let toolbar = Node::row()
        .gap(6.0)
        .align(Align::Center)
        .flex_wrap(FlexWrap::Wrap)
        .child(button("Stories", SHOW_STORIES, pane == "stories"))
        .children(control.map(|_| button("Controls", SHOW_CONTROLS, pane == "controls")))
        .child(button("About", SHOW_DETAILS, pane == "details"))
        .child(Node::spacer().flex(1.0))
        .child(sheet.close_button("Close tools"));
    let mut header = Node::column().gap(5.0).padding_xy(12.0, 0.0).child(toolbar);
    let body = match pane {
        "controls" => control.map_or_else(Vec::new, |slug| {
            vec![components::controls(model, view, slug)]
        }),
        "details" => vec![
            title(story.title, 20.0),
            caption(path),
            caption(story.summary),
        ]
        .into_iter()
        .chain(workbench::libraries(path))
        .collect(),
        _ => {
            header = header.child(workbench::search(model, view.window));
            stories(model, view.window, selected, all)
        }
    };
    let (size, insets) = geometry(model, view.window);
    sheet.render(state, size, insets, Some(header), body, None)
}

impl Scene for MobileGallery {
    fn view(&self, model: &Model, view: &View) -> Node {
        let (_, insets) = geometry(model, view.window);
        if view.route != "main" {
            return appearance::apply(
                Node::column()
                    .background_role(Background)
                    .padding_edges(insets)
                    .child(Gallery.view(model, view).flex(1.0)),
                model,
            );
        }
        let all = catalog::listed(Platform::Desktop);
        let selected = crate::selected_page(model, view.window, all.len());
        let route = all[selected];
        let path = if route.pattern == crate::file_layout_demo::HOME {
            crate::file_layout_demo::path(model, view.window)
        } else {
            route.pattern
        };
        let header = Node::row()
            .padding_xy(14.0, 5.0)
            .gap(7.0)
            .align(Align::Center)
            .child(
                Node::picture()
                    .src(model.get("brand"))
                    .width(23.0)
                    .height(23.0),
            )
            .child(title("FFCrate", 17.0))
            .child(Node::spacer().flex(1.0))
            .child(button("Theme", appearance::TOGGLE_THEME, false));
        #[cfg(debug_assertions)]
        let header = header
            .child(crate::portable::control(
                "Dev menu",
                ffcrate::devtools::TOGGLE_DEV_MENU,
                false,
            ))
            .child(button("Checks", PLATFORM_CHECK, false));
        let content = Node::column().flex(1.0).gap(6.0).child(header);
        #[cfg(debug_assertions)]
        let content = if let report @ ("running" | "ready") = model.get("mobile.check") {
            let summary = if report == "running" {
                "Running platform checks…"
            } else {
                model.get("mobile.check.result")
            };
            content.child(
                Node::column().padding_xy(14.0, 0.0).child(crate::card(
                    "Platform checks",
                    summary,
                    Node::row().flex_wrap(FlexWrap::Wrap).gap(7.0).children([
                        button("Check device services", PLATFORM_CHECK, false)
                            .enabled(report != "running"),
                        button("Schedule job", BACKGROUND_CHECK, false),
                    ]),
                )),
            )
        } else {
            content
        };
        let body = if path == "/chat-composer/" {
            Node::column().padding_xy(14.0, 5.0)
        } else {
            Node::scroll_view()
                .key(208_000 + selected as u64)
                .content_padding(Edges::axes(14.0, 6.0))
                .scroll_edge_fade(ScrollEdgeFade::new(15.0))
        };
        let mut body = body
            .flex(1.0)
            .flex_basis(Basis::Pixels(0.0))
            .gap(10.0)
            .child(title(route.page.title, 25.0).semantic(ffcrate::Semantic::Heading(1)))
            .child(caption(route.page.summary))
            .children(workbench::libraries(path));
        if let Some(matched) = catalog::find(path, Platform::Mobile) {
            body = body.children(catalog::render(
                &matched,
                &StoryView {
                    model,
                    view,
                    base: "/",
                    platform: Platform::Mobile,
                    path,
                },
            ));
        }
        let launcher = Node::pressable()
            .key(SHOW_STORIES)
            .action(SHOW_STORIES)
            .accessible_name(format!("Stories, current route {path}"))
            .gap(5.0)
            .flex(1.0)
            .height(44.0)
            .padding_xy(8.0, 4.0)
            .radius(9.0)
            .background_role(ColorRole::Control)
            .child(label(path, 12.0, ColorRole::Text).bold(true))
            .child(Node::spacer().flex(1.0))
            .child(label("Stories ↑", 12.0, Muted));
        let dock = Node::row()
            .gap(7.0)
            .padding_xy(12.0, 5.0)
            .align(Align::Center)
            .background_role(ColorRole::Surface)
            .child(launcher)
            .child(if components::control_slug(path).is_some() {
                Node::from(
                    ffcrate::Button::new(SHOW_CONTROLS, SHOW_CONTROLS, "Controls")
                        .touch_target(true),
                )
            } else {
                button("About", SHOW_DETAILS, false)
            });
        appearance::apply(
            Node::column()
                .component_type::<Self>()
                .background_role(Background)
                .padding_edges(insets)
                .child(content.child(body).child(dock))
                .children(toolbox(model, view, path, &route.page, selected, &all))
                .child(crate::toast_viewport(model, view.window)),
            model,
        )
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        #[cfg(debug_assertions)]
        if matches!(action.id, PLATFORM_CHECK | BACKGROUND_CHECK) {
            match action.kind {
                ActionKind::Press if model.get("mobile.check") != "running" => {
                    model.set("mobile.check", "running");
                    commands.push(WindowCommand::RunTask(action.id));
                }
                ActionKind::TaskSucceeded | ActionKind::TaskFailed => {
                    model.set("mobile.check", "ready");
                    model.set("mobile.check.result", &action.value);
                }
                _ => {}
            }
            return;
        }
        let mut state = State::load(model, action.window, WORKBENCH_ID);
        if action.kind == ActionKind::Press
            && matches!(action.id, SHOW_STORIES | SHOW_CONTROLS | SHOW_DETAILS)
        {
            let pane = match action.id {
                SHOW_STORIES => "stories",
                SHOW_CONTROLS => "controls",
                _ => "details",
            };
            model.set(pane_key(action.window), pane);
            if state.index().is_none() {
                state.snap_to(usize::from(pane == "stories"));
            }
            state.store(model, action.window, WORKBENCH_ID);
            return;
        }
        let (size, insets) = geometry(model, action.window);
        if sheet().update(&mut state, action, size, insets).is_some() {
            state.store(model, action.window, WORKBENCH_ID);
            return;
        }
        if action.kind == ActionKind::Press
            && let Some(index) = action
                .id
                .checked_sub(PICK_STORY)
                .filter(|value| *value < 1000)
            && catalog::listed(Platform::Desktop)
                .get(index as usize)
                .is_some_and(|route| route.page.available(Platform::Mobile))
        {
            model.set(crate::page_key(action.window), index.to_string());
            workbench::new_story(model, action.window);
            close_workbench(model, action.window);
            return;
        }
        Gallery.update(model, action, commands);
    }
}
