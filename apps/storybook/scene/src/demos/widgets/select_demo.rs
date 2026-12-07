use ffcrate::{
    Action, Align, ColorRole, Model, Node, Select, SelectOption, SelectState, Semantic,
    WindowCommand, classes,
};

use crate::{card, catalog::StoryView, label};

const ACCESS: u64 = 63_000;
const PROJECTS: u64 = 63_010;

const ACCESS_NAMES: [&str; 4] = ["Owner", "Editor", "Viewer", "Guest"];

fn access_options() -> Vec<SelectOption> {
    ACCESS_NAMES
        .iter()
        .enumerate()
        .map(|(index, name)| SelectOption::new(index as u64 + 1, *name).enabled(index != 3))
        .collect()
}

struct Project {
    name: &'static str,
    group: &'static str,
    note: &'static str,
    ready: bool,
}

const PROJECT_OPTIONS: [Project; 12] = [
    Project {
        name: "Atlas",
        group: "Design",
        note: "Brand guidelines",
        ready: true,
    },
    Project {
        name: "Nova",
        group: "Design",
        note: "Archived",
        ready: false,
    },
    Project {
        name: "Orbit",
        group: "Design",
        note: "Interface sketches",
        ready: true,
    },
    Project {
        name: "Cedar",
        group: "Design",
        note: "Illustrations",
        ready: true,
    },
    Project {
        name: "Summit",
        group: "Design",
        note: "Design tokens",
        ready: true,
    },
    Project {
        name: "Studio",
        group: "Writing",
        note: "Draft copy",
        ready: true,
    },
    Project {
        name: "Field notes",
        group: "Writing",
        note: "Draft copy",
        ready: true,
    },
    Project {
        name: "Guide",
        group: "Writing",
        note: "Tutorial drafts",
        ready: true,
    },
    Project {
        name: "Handbook",
        group: "Writing",
        note: "Reference notes",
        ready: true,
    },
    Project {
        name: "Roadmap",
        group: "Planning",
        note: "Milestones",
        ready: true,
    },
    Project {
        name: "Portfolio",
        group: "Planning",
        note: "Shared assets",
        ready: true,
    },
    Project {
        name: "Workshop",
        group: "Planning",
        note: "Workshop outline",
        ready: true,
    },
];

fn project_options() -> Vec<SelectOption> {
    PROJECT_OPTIONS
        .iter()
        .enumerate()
        .map(|(index, project)| {
            let color = if project.ready {
                ColorRole::Positive
            } else {
                ColorRole::Muted
            };
            SelectOption::new(index as u64 + 1, project.name)
                .keywords(project.note)
                .group(project.group)
                .enabled(project.ready)
                .height(48.0)
                .content(
                    Node::row()
                        .align(Align::Center)
                        .gap(9.0)
                        .child(
                            Node::spacer()
                                .width(8.0)
                                .height(8.0)
                                .radius(4.0)
                                .background_role(color),
                        )
                        .child(
                            Node::column()
                                .gap(1.0)
                                .child(label(project.name, 13.0, ColorRole::Text).bold(true))
                                .child(label(project.note, 11.0, ColorRole::Secondary)),
                        ),
                )
        })
        .collect()
}

fn access_select(options: &[SelectOption]) -> Select<'_> {
    Select::new(ACCESS, ACCESS, "Access level", options)
        .placeholder("Choose an access level")
        .clearable(true)
}

fn project_select(options: &[SelectOption]) -> Select<'_> {
    Select::new(PROJECTS, PROJECTS, "Projects", options)
        .placeholder("Add projects")
        .multiple(true)
        .searchable(true)
        .clearable(true)
        .popup_width(354.0)
        .max_list_height(235.0)
}

fn project_caption(state: &SelectState) -> Node {
    let selected = state.selected();
    let first = selected
        .first()
        .and_then(|id| PROJECT_OPTIONS.get((*id as usize).wrapping_sub(1)));
    let color = if selected.is_empty() {
        ColorRole::Secondary
    } else {
        ColorRole::Accent
    };
    let trigger = Node::pressable()
        .height(42.0)
        .gap(9.0)
        .padding_xy(11.0, 0.0)
        .radius(8.0)
        .border_role(if state.is_open() {
            ColorRole::Focus
        } else {
            ColorRole::Border
        })
        .classes(classes!("bg-accent-soft hover:bg-control"))
        .child(
            label(
                first.map_or("Add projects", |project| project.name),
                13.0,
                color,
            )
            .bold(true),
        )
        .child(Node::spacer().flex(1.0));
    trigger
        .children((!selected.is_empty()).then(|| {
            label(selected.len().to_string(), 11.0, ColorRole::OnAccent)
                .bold(true)
                .background_role(ColorRole::Accent)
                .radius(10.0)
                .padding_xy(7.0, 2.0)
        }))
        .child(
            Node::from(if state.is_open() {
                ffcrate::BuiltinIcon::ChevronUp
            } else {
                ffcrate::BuiltinIcon::ChevronDown
            })
            .color_role(color),
        )
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let window = cx.view.window;
    let access = SelectState::load(cx.model, window, ACCESS);
    let projects = SelectState::load(cx.model, window, PROJECTS);
    let picked: Vec<_> = projects
        .selected()
        .iter()
        .filter_map(|id| PROJECT_OPTIONS.get((*id as usize).wrapping_sub(1)))
        .map(|project| project.name)
        .collect();
    vec![
        card(
            "Single selection",
            "Choose a level of access. Arrow keys move through available choices.",
            access_select(&access_options()).render(&access),
        ),
        card(
            "Search and multiple selection",
            "Search by name, topic or group. The filter stays open while you choose projects.",
            Node::column()
                .gap(8.0)
                .child(
                    project_select(&project_options())
                        .trigger(project_caption(&projects))
                        .search_field(
                            Node::input()
                                .height(38.0)
                                .padding_xy(11.0, 7.0)
                                .radius(7.0)
                                .font_size(13.0)
                                .background_role(ColorRole::AccentSoft)
                                .border_role(ColorRole::Focus)
                                .placeholder("Project name or topic"),
                        )
                        .render(&projects),
                )
                .child(
                    label(
                        if picked.is_empty() {
                            "No projects selected".into()
                        } else {
                            picked.join(", ")
                        },
                        12.0,
                        ColorRole::Secondary,
                    )
                    .semantic(Semantic::Status)
                    .wrap(true),
                ),
        ),
    ]
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    let window = action.window;
    let key = action.id;
    if !matches!(key, ACCESS | PROJECTS) {
        return false;
    }
    let mut state = SelectState::load(model, window, key);
    let handled = if key == ACCESS {
        access_select(&access_options()).update(&mut state, action, commands)
    } else {
        project_select(&project_options()).update(&mut state, action, commands)
    };
    if handled {
        state.store(model, window, key);
    }
    handled
}
