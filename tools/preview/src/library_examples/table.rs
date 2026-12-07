use super::Style;

// docs:imports
use ffcrate::{Button, Node, Track, component, hooks::Scope, view};
use ffcrate_table::{Column, Date, DateRange, Table};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let single_day = use_state(|| false);
    let filter = on_press(|e| single_day.update(e, |value| !value));
    let at = |day| Date::new(2026, 11, day).unwrap();
    let rows = [(1_u64, at(20), 880_u32), (2, at(21), 720), (3, at(22), 946)];
    type Row = (u64, Date, u32);
    let columns = |project: fn(&Row) -> Node, output: fn(&Row) -> Node| {
        [
            Column::new("project", "Project", Track::Pixels(90.0), project),
            Column::new("total", "Completed", Track::Fr(1.0), output),
        ]
    };
    let end = if *single_day.get() {
        "2026-11-20"
    } else {
        "2026-11-22"
    };
    let range = DateRange::parse("2026-11-20", end).unwrap();
    let count = rows.iter().filter(|row| range.contains(row.1)).count();
    let caption = format!("Entries in period: {count}");
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            let columns = columns(
                |row| Node::label().text(format!("№{}", row.0)),
                |row| Node::label().text(format!("{} items", row.2)),
            );
            let table = Table::new(25, "Projects", &columns, &rows, |row| row.0)
                .period(range, |row| row.1)
                .height(140.0);
            Node::column()
                .gap(8.0)
                .child(Node::label().text(caption))
                .child(Button::new(filter, filter, "One day / three days"))
                .child(table)
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            let columns = columns(
                |row| view! { <Text text={format!("№{}", row.0)}/> },
                |row| view! { <Text text={format!("{} items", row.2)}/> },
            );
            view! {
                <Column gap={8.0}>
                    <Text text={caption}/>
                    <Button key={filter} action={filter} label="One day / three days"/>
                    <Table key={25} label="Projects" columns={&columns} rows={&rows} row_id={|row| row.0}
                           period={(range, |row| row.1)} height={140.0}/>
                </Column>
            }
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            let columns = columns(
                |row| view! { <Text text={format!("№{}", row.0)}/> },
                |row| view! { <Text text={format!("{} items", row.2)}/> },
            );
            view! {
                <Column gap={8.0}>
                    <Button key={filter} action={filter} label={caption}/>
                    <Table key={25} label="Projects" columns={&columns} rows={&rows} row_id={|row| row.0}
                           period={(range, |row| row.1)} height={140.0}/>
                </Column>
            }
            // docs:end
        }
    }
}
