use ffcrate::{
    Action, ActionKind, Checkbox, ColorRole, Edges, Model, Node, ScrollEdgeFade, Semantic,
    StickySidebar, Switch,
};

use crate::{card, catalog::StoryView, label, title};

const COMPACT: u64 = 64_001;
const FILTER_START: u64 = 64_010;
const GROUPS: [(&str, [&str; 4]); 4] = [
    (
        "Planning",
        [
            "Brief added",
            "Scope reviewed",
            "Timeline updated",
            "Kickoff complete",
        ],
    ),
    (
        "Design",
        [
            "Draft shared",
            "Layout revised",
            "Asset added",
            "Design sent for review",
        ],
    ),
    (
        "Review",
        [
            "Review started",
            "Feedback added",
            "Blocker cleared",
            "Draft approved",
        ],
    ),
    (
        "Delivery",
        [
            "Files shared",
            "Archive created",
            "Checklist complete",
            "Release published",
        ],
    ),
];

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let window = cx.view.window;
    let compact = cx.model.get(&setting(window, COMPACT)) == "yes";
    let filters = GROUPS.iter().take(if compact { 1 } else { GROUPS.len() });
    let panel = Node::column()
        .padding(13.0)
        .gap(10.0)
        .radius(10.0)
        .background_role(ColorRole::Field)
        .border_role(ColorRole::Border)
        .child(title("Event filters", 16.0))
        .children(filters.enumerate().map(|(group, (heading, names))| {
            Node::column()
                .gap(3.0)
                .child(label(*heading, 12.0, ColorRole::Secondary).bold(true))
                .children(names.iter().enumerate().map(|(index, name)| {
                    let action = filter(group, index);
                    Checkbox::new(action, action, *name, included(cx.model, window, action)).into()
                }))
        }));
    let events: Vec<_> = (0..32)
        .filter_map(|entry| {
            let group = entry % GROUPS.len();
            let index = (entry / GROUPS.len()) % GROUPS[group].1.len();
            included(cx.model, window, filter(group, index)).then(|| {
                let (department, kinds) = GROUPS[group];
                let minute = 8 * 60 + entry * 3;
                Node::column()
                    .height(65.0)
                    .padding_xy(13.0, 10.0)
                    .gap(4.0)
                    .radius(8.0)
                    .background_role(ColorRole::Surface)
                    .border_role(ColorRole::Border)
                    .child(title(kinds[index], 14.0))
                    .child(label(
                        format!(
                            "{minute_h:02}:{minute_m:02} · {department} · #{order}",
                            minute_h = minute / 60,
                            minute_m = minute % 60,
                            order = 4100 + entry
                        ),
                        12.0,
                        ColorRole::Secondary,
                    ))
            })
        })
        .collect();
    let count = events.len();
    let log = Node::column()
        .flex(1.0)
        .gap(7.0)
        .child(label("Workspace", 13.0, ColorRole::Secondary).bold(true))
        .children(events);
    let scroll = Node::scroll_view()
        .key(64_002)
        .semantic(Semantic::Section)
        .accessible_name("Activity log")
        .height(458.0)
        .gap(12.0)
        .content_padding(Edges::all(12.0))
        .scroll_edge_fade(ScrollEdgeFade::new(12.0).start(0.0))
        .radius(10.0)
        .background_role(ColorRole::Background)
        .border_role(ColorRole::Border)
        .child(label(
            format!("{count} of 32 events"),
            13.0,
            ColorRole::Secondary,
        ))
        .child(
            Node::row()
                .gap(12.0)
                .child(
                    Node::from(StickySidebar::new(64_003, panel).spacing(10.0, 10.0)).width(207.0),
                )
                .child(log),
        )
        .child(
            Node::column()
                .semantic(Semantic::Footer)
                .height(100.0)
                .padding(14.0)
                .gap(5.0)
                .radius(8.0)
                .background_role(ColorRole::Surface)
                .child(title("End of log", 14.0))
                .child(
                    label(
                        "The sidebar stays inside the log section.",
                        12.0,
                        ColorRole::Secondary,
                    )
                    .wrap(true),
                ),
        );
    vec![card(
        "Activity log",
        "Scroll down to pin the bottom of the filters, then scroll up to pin the top. Compact filters show how a short panel stays at the top.",
        Node::column()
            .gap(9.0)
            .child(Switch::new(COMPACT, COMPACT, "Compact filters", compact))
            .child(scroll),
    )]
}

pub(crate) fn update(model: &mut Model, action: &Action) -> bool {
    if action.kind != ActionKind::Press {
        return false;
    }
    let key = setting(action.window, action.id);
    if action.id == COMPACT {
        let value = if model.get(&key) == "yes" {
            "no"
        } else {
            "yes"
        };
        model.set(key, value);
    } else if (FILTER_START..FILTER_START + (GROUPS.len() * GROUPS[0].1.len()) as u64)
        .contains(&action.id)
    {
        let value = if model.get(&key) == "off" {
            "on"
        } else {
            "off"
        };
        model.set(key, value);
    } else {
        return false;
    }
    true
}

fn filter(group: usize, index: usize) -> u64 {
    FILTER_START + (group * GROUPS[0].1.len() + index) as u64
}

fn included(model: &Model, window: u64, id: u64) -> bool {
    model.get(&setting(window, id)) != "off"
}

fn setting(window: u64, id: u64) -> String {
    format!("sticky:{window}:{id}")
}
