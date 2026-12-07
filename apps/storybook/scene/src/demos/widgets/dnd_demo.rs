use ffcrate::{
    Action, ActionKind, Align, ColorRole, Distribution, Easing, Edges, Field, FlexWrap, Model,
    Node, Pose, ScrollbarVisibility, SegmentedOption, SegmentedRadioGroup, Switch, Track,
    dnd::{DropAnimation, ItemPlacement, Layout, Mode, PickupAnimation, Sortable},
};

use crate::{button, caption, card, catalog::StoryView, label};

const GROUP: u64 = 68_001;
const DROP: u64 = 68_002;
const MODE: u64 = 68_003;
const LAYOUT: u64 = 68_006;
const RESET: u64 = 68_009;
const PICKUP: u64 = 68_010;
const RELEASE: u64 = 68_020;
const CUSTOM_VIEWS: u64 = 68_030;
const KANBAN: u64 = 68_400;
const KANBAN_DROP: u64 = 68_410;
const KANBAN_NOTE: u64 = 68_420;
const KANBAN_ITEM: u64 = 68_430;
const KANBAN_HANDLE: u64 = 68_440;
const KANBAN_RESET: u64 = 68_450;
const FIRST_ITEM: u64 = 68_101;
const FIRST_HANDLE: u64 = 68_201;
const FIRST_NOTE: u64 = 68_301;
const ITEMS: [&str; 7] = [
    "Draft",
    "Review",
    "Approval",
    "Packing",
    "Dispatch",
    "Stock review",
    "Setup",
];

fn state(window: u64, name: &str) -> String {
    format!("sortable:{window}:{name}")
}

fn order(model: &Model, window: u64) -> Vec<u64> {
    let value = model.get(&state(window, "order"));
    if value.is_empty() {
        return (FIRST_ITEM..FIRST_ITEM + ITEMS.len() as u64).collect();
    }
    value.split(',').filter_map(|id| id.parse().ok()).collect()
}

fn grip() -> Node {
    Node::grid()
        .columns([Track::Pixels(3.0), Track::Pixels(3.0)])
        .width(9.0)
        .gap(3.0)
        .children((0..6).map(|_| {
            Node::spacer()
                .width(3.0)
                .height(3.0)
                .radius(1.5)
                .background_role(ColorRole::Secondary)
        }))
}

fn item(group: Sortable, model: &Model, window: u64, id: u64) -> Node {
    let index = id - FIRST_ITEM;
    let name = ITEMS[index as usize];
    let handle = group
        .handle(id, FIRST_HANDLE + index, name)
        .width(32.0)
        .height(34.0)
        .justify_content(Distribution::Center)
        .background_role(ColorRole::Control)
        .radius(6.0)
        .child(grip());
    let note = FIRST_NOTE + index;
    let card = Node::column()
        .gap(6.0)
        .padding(8.0)
        .background_role(ColorRole::Surface)
        .border_role(ColorRole::Border)
        .radius(8.0)
        .child(
            Node::row()
                .gap(8.0)
                .align(Align::Center)
                .child(handle)
                .child(label(name, 14.0, ColorRole::Text).bold(true)),
        )
        .child(
            Field::new(note, note, format!("Note for {name}"))
                .height(30.0)
                .placeholder("Project note")
                .value(model.get(&state(window, &format!("note:{id}"))))
                .control(),
        );
    if model.get(&state(window, "custom-views")) != "yes" {
        return group.item(id, card);
    }
    let mut inline = Some(card);
    group.item_with(id, |placement| match placement {
        ItemPlacement::Inline => inline.take(),
        ItemPlacement::Placeholder => Some(
            Node::column()
                .justify_content(Distribution::Center)
                .align(Align::Center)
                .border_role(ColorRole::Accent)
                .background_role(ColorRole::Field)
                .radius(8.0)
                .child(label("Drop here", 13.0, ColorRole::Secondary)),
        ),
        ItemPlacement::Overlay => Some(
            Node::column()
                .justify_content(Distribution::Center)
                .padding(12.0)
                .gap(4.0)
                .border_role(ColorRole::Accent)
                .background_role(ColorRole::Surface)
                .radius(8.0)
                .child(label(name, 15.0, ColorRole::Text).bold(true))
                .child(label("Moving in task queue", 12.0, ColorRole::Secondary)),
        ),
    })
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let window = cx.view.window;
    let model = cx.model;
    let mode = if model.get(&state(window, "mode")) == "swap" {
        Mode::Swap
    } else {
        Mode::Move
    };
    let grid = model.get(&state(window, "layout")) == "grid";
    let pickup = model
        .get(&state(window, "pickup"))
        .parse::<u64>()
        .unwrap_or(1);
    let release = model
        .get(&state(window, "release"))
        .parse::<u64>()
        .unwrap_or(1);
    let group = Sortable::new(GROUP, DROP, mode)
        .layout(if grid { Layout::Grid } else { Layout::Vertical })
        .pickup_animation(match pickup {
            2 => PickupAnimation::tilt(),
            3 => PickupAnimation::pop(),
            4 => PickupAnimation::custom(
                Pose::IDENTITY.scale(0.96, 0.96).rotate(6.0),
                260,
                Easing::SineInOut,
            ),
            _ => PickupAnimation::lift(),
        })
        .drop_animation(match release {
            2 => DropAnimation::arc(),
            3 => DropAnimation::snap(),
            4 => DropAnimation::custom(420, Easing::SineInOut, 48.0),
            _ => DropAnimation::glide(),
        });
    let narrow = model
        .dimensions(window)
        .is_some_and(|size| size.window().width() < 560.0);
    let sequence = order(model, window);
    let board = if grid && !narrow {
        Node::grid().columns([Track::Fr(1.0), Track::Fr(1.0)])
    } else {
        Node::column()
    };
    let mode_choice = SegmentedRadioGroup::new(
        MODE,
        MODE,
        "Reordering mode",
        [
            SegmentedOption::new(MODE + 1, 1, "Move"),
            SegmentedOption::new(MODE + 2, 2, "Swap"),
        ],
    )
    .selected(if mode == Mode::Move { 1 } else { 2 });
    let layout_choice = SegmentedRadioGroup::new(
        LAYOUT,
        LAYOUT,
        "Card layout",
        [
            SegmentedOption::new(LAYOUT + 1, 1, "List"),
            SegmentedOption::new(LAYOUT + 2, 2, "Grid"),
        ],
    )
    .selected(if grid { 2 } else { 1 });
    let settings = Node::row()
        .align(Align::Center)
        .gap(8.0)
        .flex_wrap(FlexWrap::Wrap)
        .child(mode_choice)
        .child(layout_choice)
        .child(button("Reset order", RESET, false));
    let animations = Node::row()
        .gap(8.0)
        .align(Align::Center)
        .flex_wrap(FlexWrap::Wrap)
        .child(animation_choice(
            PICKUP,
            "Pickup animation",
            ["Lift", "Tilt", "Pop", "Custom"],
            pickup,
        ))
        .child(animation_choice(
            RELEASE,
            "Drop animation",
            ["Glide", "Arc", "Snap", "Custom"],
            release,
        ))
        .child(Switch::new(
            CUSTOM_VIEWS,
            CUSTOM_VIEWS,
            "Custom placeholder and preview",
            model.get(&state(window, "custom-views")) == "yes",
        ));
    let instruction = match mode {
        Mode::Move => "Drop into a new position to shift the cards between the two positions.",
        Mode::Swap => "Drop over another card to exchange their positions.",
    };
    let board = group.container(
        board
            .gap(8.0)
            .children(sequence.iter().map(|&id| item(group, model, window, id))),
    );
    let summary = sequence
        .iter()
        .map(|&id| ITEMS[(id - FIRST_ITEM) as usize])
        .collect::<Vec<_>>()
        .join("  →  ");
    vec![card("Task queue", instruction, Node::column().gap(12.0)
        .child(settings)
        .child(animations)
        .child(caption("Drag the grip. With a keyboard use Space, the arrow keys, and Space again. Escape cancels."))
        .child(Node::scroll_view().key(GROUP + 20).height(390.0).content_padding(Edges::all(8.0))
            .scrollbar(ScrollbarVisibility::Always).background_role(ColorRole::Field).radius(8.0).child(board))
        .child(Node::label().text(summary).font_size(12.0).color_role(ColorRole::Secondary).wrap(true)))]
}

fn animation_choice(key: u64, name: &str, labels: [&str; 4], selected: u64) -> SegmentedRadioGroup {
    SegmentedRadioGroup::new(
        key,
        key,
        name,
        labels.into_iter().enumerate().map(|(index, title)| {
            let id = index as u64 + 1;
            SegmentedOption::new(key + id, id, title)
        }),
    )
    .selected(selected)
}

pub(crate) fn update(model: &mut Model, action: &Action) -> bool {
    let window = action.window;
    match (action.kind, action.id) {
        (ActionKind::ItemPress, MODE) => model.set(
            state(window, "mode"),
            if action.item == Some(2) {
                "swap"
            } else {
                "move"
            },
        ),
        (ActionKind::ItemPress, LAYOUT) => model.set(
            state(window, "layout"),
            if action.item == Some(2) {
                "grid"
            } else {
                "list"
            },
        ),
        (ActionKind::ItemPress, PICKUP | RELEASE) => {
            let name = if action.id == PICKUP {
                "pickup"
            } else {
                "release"
            };
            model.set(state(window, name), action.item.unwrap_or(1).to_string());
        }
        (ActionKind::Press, CUSTOM_VIEWS) => {
            let key = state(window, "custom-views");
            let value = if model.get(&key) == "yes" {
                "no"
            } else {
                "yes"
            };
            model.set(key, value);
        }
        (ActionKind::Press, RESET) => model.set(state(window, "order"), ""),
        (ActionKind::Reorder, DROP) => {
            let mut sequence = order(model, window);
            if action
                .reorder()
                .is_some_and(|change| change.apply(&mut sequence, |id| *id) == Ok(true))
            {
                model.set(
                    state(window, "order"),
                    sequence
                        .iter()
                        .map(u64::to_string)
                        .collect::<Vec<_>>()
                        .join(","),
                );
            }
        }
        (ActionKind::Change, id) if (FIRST_NOTE..FIRST_NOTE + ITEMS.len() as u64).contains(&id) => {
            model.set(
                state(window, &format!("note:{}", FIRST_ITEM + id - FIRST_NOTE)),
                &action.value,
            );
        }
        _ => return false,
    }
    true
}

fn board_order(model: &Model, window: u64) -> [Vec<u64>; 3] {
    let initial = [&[KANBAN_ITEM, KANBAN_ITEM + 1][..], &[KANBAN_ITEM + 2], &[]];
    std::array::from_fn(|column| {
        model
            .get(&state(window, &format!("column:{column}")))
            .strip_prefix('=')
            .map_or_else(
                || initial[column].to_vec(),
                |items| items.split(',').filter_map(|id| id.parse().ok()).collect(),
            )
    })
}

pub(crate) fn kanban(cx: &StoryView<'_>) -> Vec<Node> {
    let model = cx.model;
    let window = cx.view.window;
    let names = ["Queue", "In progress", "Done"];
    let cards = ["Draft", "Review", "Approval"];
    let columns = board_order(model, window);
    let board = Node::row().width(714.0).gap(10.0).children(
        names
            .into_iter()
            .zip(columns)
            .enumerate()
            .map(|(column, (name, items))| {
                let group = Sortable::new(KANBAN + column as u64 + 1, KANBAN_DROP, Mode::Move)
                    .board(KANBAN);
                let content = group.container(
                    Node::column()
                        .accessible_name(name)
                        .width(228.0)
                        .height(238.0)
                        .padding(8.0)
                        .gap(8.0)
                        .radius(9.0)
                        .background_role(ColorRole::Field)
                        .children(items.into_iter().map(|id| {
                            let index = id - KANBAN_ITEM;
                            let title = cards[index as usize];
                            let handle = group
                                .handle(id, KANBAN_HANDLE + index, format!("Move {title}"))
                                .width(28.0)
                                .height(28.0)
                                .justify_content(Distribution::Center)
                                .child(grip());
                            group.item(
                                id,
                                Node::column()
                                    .padding(6.0)
                                    .gap(6.0)
                                    .radius(7.0)
                                    .background_role(ColorRole::Surface)
                                    .border_role(ColorRole::Border)
                                    .child(
                                        Node::row()
                                            .gap(6.0)
                                            .align(Align::Center)
                                            .child(handle)
                                            .child(label(title, 14.0, ColorRole::Text).bold(true)),
                                    )
                                    .child(
                                        Field::new(
                                            KANBAN_NOTE + index,
                                            KANBAN_NOTE + index,
                                            format!("Note for {title}"),
                                        )
                                        .height(28.0)
                                        .placeholder("Project note")
                                        .value(
                                            model.get(&state(
                                                window,
                                                &format!("kanban-note:{index}"),
                                            )),
                                        )
                                        .control(),
                                    ),
                            )
                        })),
                );
                Node::column()
                    .width(228.0)
                    .gap(7.0)
                    .child(label(name, 15.0, ColorRole::Text).bold(true))
                    .child(content)
            }),
    );
    vec![card(
        "Project board",
        "Drag a card into another column. With a keyboard, pick it up with Space and use the arrow keys.",
        Node::column()
            .gap(12.0)
            .child(
                Node::scroll_view()
                    .key(KANBAN + 5)
                    .direction(ffcrate::Direction::Row)
                    .height(290.0)
                    .content_padding(Edges::all(6.0))
                    .child(board),
            )
            .child(button("Reset board", KANBAN_RESET, false)),
    )]
}

pub(crate) fn update_board(model: &mut Model, action: &Action) -> bool {
    let window = action.window;
    let column = |id: u64| {
        id.checked_sub(KANBAN + 1)
            .filter(|&index| index < 3)
            .map(|index| index as usize)
    };
    let mut columns = board_order(model, window);
    match (action.kind, action.id) {
        (ActionKind::Press, KANBAN_RESET) => {
            for index in 0..columns.len() {
                model.set(state(window, &format!("column:{index}")), "");
            }
            return true;
        }
        (ActionKind::Change, id) if (KANBAN_NOTE..KANBAN_NOTE + 3).contains(&id) => {
            model.set(
                state(window, &format!("kanban-note:{}", id - KANBAN_NOTE)),
                &action.value,
            );
            return true;
        }
        (ActionKind::Reorder, KANBAN_DROP) => {
            if let Some(change) = action.transfer() {
                if let (Some(from), Some(to)) = (column(change.source), column(change.destination))
                    && let Ok([source, destination]) = columns.get_disjoint_mut([from, to])
                {
                    let _ = change.apply(source, destination, |id| *id);
                }
            } else if let (Some(index), Some(change)) = (column(action.target), action.reorder()) {
                let _ = change.apply(&mut columns[index], |id| *id);
            }
        }
        _ => return false,
    }
    for (index, ids) in columns.into_iter().enumerate() {
        let order = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        model.set(
            state(window, &format!("column:{index}")),
            format!("={order}"),
        );
    }
    true
}
