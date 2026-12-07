use ffcrate::{
    Action, ActionKind, Button, ButtonVariant, ColorRole, Field, InputKind, Model, Node, Semantic,
    Track,
};
use ffcrate_table::{Column, Date, DateRange, RangeError, Sort, Table};
use std::collections::BTreeSet;

use crate::{card, catalog::StoryView};

const START: u64 = 62_010;
const END: u64 = 62_011;
const APPLY: u64 = 62_012;
const RESET: u64 = 62_013;
const RECENT: u64 = 62_014;
const SELECT: u64 = 62_015;
const DATE_SORT: u64 = 62_016;
const PROJECT_SORT: u64 = 62_017;
const ITEMS_SORT: u64 = 62_018;
const MINUTES_SORT: u64 = 62_019;

struct Activity {
    id: u64,
    date: Date,
    project: &'static str,
    items: u32,
    minutes: u32,
}

const COLUMNS: [Column<Activity>; 4] = [
    Column::<Activity>::new("date", "Activity date", Track::Pixels(110.0), |row| {
        text(row.date.to_string())
    })
    .sortable(DATE_SORT, |a, b| a.date.cmp(&b.date)),
    Column::<Activity>::new("project", "Project", Track::Fr(1.0), |row| {
        text(row.project)
    })
    .sortable(PROJECT_SORT, |a, b| a.project.cmp(b.project)),
    Column::<Activity>::new("items", "Items", Track::Pixels(86.0), |row| {
        text(row.items.to_string())
    })
    .sortable(ITEMS_SORT, |a, b| a.items.cmp(&b.items)),
    Column::<Activity>::new("minutes", "Minutes", Track::Pixels(104.0), |row| {
        text(row.minutes.to_string())
    })
    .sortable(MINUTES_SORT, |a, b| a.minutes.cmp(&b.minutes)),
];

fn text(value: impl Into<String>) -> Node {
    Node::label()
        .font_size(13.0)
        .text(value)
        .color_role(ColorRole::Text)
}

fn key(window: u64, field: &str) -> String {
    format!("activity-table:{window}:{field}")
}

fn sort(model: &Model, window: u64) -> Option<Sort> {
    let (column, direction) = model.get(&key(window, "sort")).split_once(':')?;
    let column = match column {
        "date" => "date",
        "project" => "project",
        "items" => "items",
        "minutes" => "minutes",
        _ => return None,
    };
    Some(Sort {
        column,
        ascending: direction == "asc",
    })
}

fn selected(model: &Model, window: u64) -> BTreeSet<u64> {
    model
        .get(&key(window, "selected"))
        .split(',')
        .filter_map(|token| token.parse().ok())
        .collect()
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let window = cx.view.window;
    let count = crate::components::example_parameter(cx.model, window, "activity-table", "rows")
        .parse::<u32>()
        .unwrap_or(144);
    let selectable =
        crate::components::example_parameter(cx.model, window, "activity-table", "selectable")
            != "off";
    let rows: Vec<_> = (0..count)
        .map(|index| Activity {
            id: 70_000 + u64::from(index),
            date: Date::new(2026, 11, 16 + (index % 12) as u8).expect("valid sample date"),
            project: ["Atlas", "Nova", "Cedar", "Orbit"][index as usize % 4],
            items: 3 + (index * 7) % 60,
            minutes: (index * 17) % 81,
        })
        .collect();
    let start = cx.model.get(&key(window, "start"));
    let end = cx.model.get(&key(window, "end"));
    let error = DateRange::parse(start, end).err();
    let applied = DateRange::parse(
        cx.model.get(&key(window, "from")),
        cx.model.get(&key(window, "to")),
    )
    .unwrap_or_default();
    let selected = selected(cx.model, window);
    let mut table = Table::new(62_030, "Activity records", &COLUMNS, &rows, |row| row.id)
        .sort(sort(cx.model, window))
        .period(applied, |row| row.date)
        .height(258.0);
    if selectable {
        table = table.selection(SELECT, &selected);
    }
    let count = table.matching_rows();
    let mut start_field = Field::new(62_021, START, "From")
        .kind(InputKind::Date)
        .value(start)
        .placeholder("YYYY-MM-DD")
        .help("Inclusive · YYYY-MM-DD");
    let mut end_field = Field::new(62_022, END, "Through")
        .kind(InputKind::Date)
        .value(end)
        .placeholder("YYYY-MM-DD")
        .help("Inclusive · YYYY-MM-DD");
    if let Some(error) = error {
        match error {
            RangeError::StartDate => start_field = start_field.error(error.to_string()),
            RangeError::EndDate | RangeError::Order => {
                end_field = end_field.error(error.to_string())
            }
        }
    }
    vec![card(
        "Recent activity",
        "Filter the sample records by date, then sort columns or pick individual rows.",
        Node::column()
            .gap(12.0)
            .child(
                Node::form()
                    .action(APPLY)
                    .gap(12.0)
                    .child(
                        Node::row()
                            .gap(12.0)
                            .child(Node::from(start_field).flex(1.0))
                            .child(Node::from(end_field).flex(1.0)),
                    )
                    .child(
                        Node::row().gap(8.0).children([
                            Node::from(
                                Button::new(62_023, APPLY, "Apply period")
                                    .variant(ButtonVariant::Primary)
                                    .enabled(error.is_none()),
                            )
                            .semantic(Semantic::Submit),
                            Button::new(62_024, RECENT, "Last seven days").into(),
                            Button::new(62_025, RESET, "Clear period").into(),
                        ]),
                    ),
            )
            .child(
                text(format!("{count} entries · {} selected", selected.len()))
                    .semantic(Semantic::Status),
            )
            .child(table),
    )]
}

pub(crate) fn update(model: &mut Model, action: &Action) -> bool {
    let window = action.window;
    match (action.kind, action.id) {
        (ActionKind::Change, START | END) => {
            model.set(
                key(window, if action.id == START { "start" } else { "end" }),
                &action.value,
            );
        }
        (ActionKind::Press, APPLY) | (ActionKind::Submit, START | END | APPLY) => {
            let start = model.get(&key(window, "start")).to_owned();
            let end = model.get(&key(window, "end")).to_owned();
            if DateRange::parse(&start, &end).is_ok() {
                model.set(key(window, "from"), start);
                model.set(key(window, "to"), end);
            }
        }
        (ActionKind::Press, RECENT | RESET) => {
            let (start, end) = if action.id == RECENT {
                ("2026-11-21", "2026-11-27")
            } else {
                ("", "")
            };
            for name in ["start", "from"] {
                model.set(key(window, name), start);
            }
            for name in ["end", "to"] {
                model.set(key(window, name), end);
            }
        }
        (ActionKind::ItemPress, SELECT) => {
            let Some(row) = action.item else {
                return false;
            };
            let mut selected = selected(model, window);
            if !selected.remove(&row) {
                selected.insert(row);
            }
            model.set(
                key(window, "selected"),
                selected
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
        (ActionKind::Press, DATE_SORT | PROJECT_SORT | ITEMS_SORT | MINUTES_SORT) => {
            let column = match action.id {
                DATE_SORT => "date",
                PROJECT_SORT => "project",
                ITEMS_SORT => "items",
                _ => "minutes",
            };
            let sort = Sort::toggle(sort(model, window), column);
            model.set(
                key(window, "sort"),
                format!("{column}:{}", if sort.ascending { "asc" } else { "desc" }),
            );
        }
        _ => return false,
    }
    true
}
