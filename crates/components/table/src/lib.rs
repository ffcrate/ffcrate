#![no_std]
//! Tables with stable row/column identity and a shared renderer for native and web.

extern crate alloc;

use alloc::{collections::BTreeSet, string::String, vec::Vec};
use core::cmp::Ordering;

use ffcrate::{
    Align, BuiltinIcon, Button, ButtonSize, ButtonVariant, Checkbox, ColorRole, DateTime, Node,
    Semantic, TemporalRange, Track,
};

mod date;
pub use date::{Date, DateError, DateRange, RangeError};

type Compare<T> = fn(&T, &T) -> Ordering;
type RowDate<T> = fn(&T) -> Date;
type RowDateTime<T> = fn(&T) -> DateTime;

pub struct Column<T> {
    id: &'static str,
    title: &'static str,
    width: Track,
    cell: fn(&T) -> Node,
    sort: Option<(u64, Compare<T>)>,
}

impl<T> Column<T> {
    pub const fn new(
        id: &'static str,
        title: &'static str,
        width: Track,
        cell: fn(&T) -> Node,
    ) -> Self {
        Self {
            id,
            title,
            width,
            cell,
            sort: None,
        }
    }

    pub const fn sortable(mut self, action: u64, compare: Compare<T>) -> Self {
        self.sort = Some((action, compare));
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub column: &'static str,
    pub ascending: bool,
}

impl Sort {
    pub fn toggle(previous: Option<Self>, column: &'static str) -> Self {
        Self {
            column,
            ascending: !previous.is_some_and(|sort| sort.column == column && sort.ascending),
        }
    }
}

/// The app owns its rows, ordering choice and selection. The table uses IDs
/// rather than visual indices for events and remembers its viewport by key.
pub struct Table<'a, T> {
    key: u64,
    name: String,
    columns: &'a [Column<T>],
    rows: &'a [T],
    row_id: fn(&T) -> u64,
    sort: Option<Sort>,
    period: Option<(DateRange, RowDate<T>)>,
    date_time_period: Option<(TemporalRange<DateTime>, RowDateTime<T>)>,
    selection: Option<(u64, &'a BTreeSet<u64>)>,
    viewport_height: f32,
    row_height: f32,
}

impl<'a, T> Table<'a, T> {
    pub fn new(
        key: u64,
        name: impl Into<String>,
        columns: &'a [Column<T>],
        rows: &'a [T],
        row_id: fn(&T) -> u64,
    ) -> Self {
        Self {
            key,
            name: name.into(),
            columns,
            rows,
            row_id,
            sort: None,
            period: None,
            date_time_period: None,
            selection: None,
            viewport_height: 300.0,
            row_height: 42.0,
        }
    }

    pub fn sort(mut self, sort: Option<Sort>) -> Self {
        self.sort = sort;
        self
    }

    pub fn period(mut self, period: DateRange, date: RowDate<T>) -> Self {
        self.period = Some((period, date));
        self
    }

    /// Apply a period and its row date function together.
    pub fn with_period(self, (period, date): (DateRange, RowDate<T>)) -> Self {
        self.period(period, date)
    }

    /// Filter by both date and time, including the two endpoints.
    pub fn date_time_period(
        mut self,
        range: TemporalRange<DateTime>,
        date_time: RowDateTime<T>,
    ) -> Self {
        self.date_time_period = Some((range, date_time));
        self
    }

    /// Selection emits `ItemPress` with the row ID in `Action::item`.
    pub fn selection(mut self, action: u64, selected: &'a BTreeSet<u64>) -> Self {
        self.selection = Some((action, selected));
        self
    }

    pub fn height(mut self, viewport_height: f32) -> Self {
        if viewport_height.is_finite() {
            self.viewport_height = viewport_height.max(self.row_height);
        }
        self
    }

    fn visible(&self, row: &T) -> bool {
        self.period
            .is_none_or(|(period, date)| period.contains(date(row)))
            && self
                .date_time_period
                .is_none_or(|(range, date_time)| range.contains(date_time(row)))
    }

    pub fn matching_rows(&self) -> usize {
        self.rows.iter().filter(|row| self.visible(row)).count()
    }

    fn ordered_rows(&self) -> Vec<&T> {
        let mut rows: Vec<_> = self.rows.iter().filter(|row| self.visible(row)).collect();
        if let Some(sort) = self.sort
            && let Some((_, compare)) = self
                .columns
                .iter()
                .find(|column| column.id == sort.column)
                .and_then(|column| column.sort)
        {
            rows.sort_by(|a, b| {
                let order = compare(a, b);
                if sort.ascending {
                    order
                } else {
                    order.reverse()
                }
            });
        }
        rows
    }

    fn tracks(&self) -> Vec<Track> {
        let mut tracks = Vec::new();
        if self.selection.is_some() {
            tracks.push(Track::Pixels(53.0));
        }
        tracks.extend(self.columns.iter().map(|column| column.width));
        tracks
    }

    fn header(&self, tracks: &[Track]) -> Node {
        let mut header = Node::grid()
            .semantic(Semantic::TableRow)
            .columns(tracks.iter().copied())
            .height(self.row_height)
            .padding_xy(8.0, 0.0)
            .gap(7.0)
            .background_role(ColorRole::Control);
        if self.selection.is_some() {
            header = header.child(cell(
                Semantic::ColumnHeader(None),
                Node::label().text("Pick").bold(true).font_size(12.0),
            ));
        }
        for column in self.columns {
            let direction = self
                .sort
                .filter(|sort| sort.column == column.id)
                .map(|sort| sort.ascending);
            let label = if let Some((action, _)) = column.sort {
                let mut button =
                    Button::new(scoped(self.key ^ 0x95b9_2c42, action), action, column.title)
                        .size(ButtonSize::S)
                        .align_content(Align::Start)
                        .variant(ButtonVariant::Ghost);
                if let Some(ascending) = direction {
                    let icon = if ascending {
                        BuiltinIcon::ArrowUp
                    } else {
                        BuiltinIcon::ArrowDown
                    };
                    button = button.trailing(icon.render(ffcrate::IconSize::Xs));
                }
                Node::from(button).padding_xy(0.0, 0.0)
            } else {
                Node::label().text(column.title).font_size(13.0).bold(true)
            };
            header = header.child(cell(Semantic::ColumnHeader(direction), label));
        }
        Node::column().semantic(Semantic::TableHeader).child(header)
    }

    fn row(&self, row: &T, tracks: &[Track], index: usize) -> Node {
        let id = (self.row_id)(row);
        let selected = self.selection.is_some_and(|(_, keys)| keys.contains(&id));
        let surface = if selected {
            ColorRole::Selection
        } else if index.is_multiple_of(2) {
            ColorRole::Surface
        } else {
            ColorRole::Background
        };
        let mut line = Node::grid()
            .key(scoped(self.key, id))
            .semantic(Semantic::TableRow)
            .columns(tracks.iter().copied())
            .height(self.row_height)
            .padding_xy(8.0, 0.0)
            .gap(7.0)
            .background_role(surface);
        if let Some((action, _)) = self.selection {
            line = line.child(cell(
                Semantic::TableCell,
                Node::from(Checkbox::new(
                    scoped(self.key ^ 0x25ae_930c, id),
                    action,
                    "",
                    selected,
                ))
                .action_item(id)
                .accessible_name(alloc::format!("Select row {id}")),
            ));
        }
        for column in self.columns {
            line = line.child(cell(Semantic::TableCell, (column.cell)(row)));
        }
        line
    }
}

impl<T> From<Table<'_, T>> for Node {
    fn from(table: Table<'_, T>) -> Self {
        let tracks = table.tracks();
        let rows = table.ordered_rows();
        let body = if rows.is_empty() {
            Self::label()
                .semantic(Semantic::Status)
                .text("No rows in this period.")
                .color_role(ColorRole::Secondary)
                .padding(16.0)
        } else {
            Self::virtual_rows()
                .key(scoped(table.key ^ 0x37a9_e26d, 0))
                .semantic(Semantic::TableBody)
                .row_height(table.row_height)
                .height(table.viewport_height)
                .children(
                    rows.into_iter()
                        .enumerate()
                        .map(|(index, row)| table.row(row, &tracks, index)),
                )
        };
        Self::column()
            .key(table.key)
            .semantic(Semantic::Table)
            .accessible_name(table.name.clone())
            .background_role(ColorRole::Surface)
            .border_role(ColorRole::Border)
            .radius(8.0)
            .child(table.header(&tracks))
            .child(body)
    }
}

fn cell(semantic: Semantic, content: Node) -> Node {
    Node::column()
        .semantic(semantic)
        .child(Node::spacer().flex(1.0))
        .child(content)
        .child(Node::spacer().flex(1.0))
}

fn scoped(table: u64, key: u64) -> u64 {
    (table.rotate_left(31) ^ key.wrapping_mul(0x9e37_79b9_7f4a_7c15)).max(1)
}
