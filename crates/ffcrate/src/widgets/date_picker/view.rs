use alloc::{
    format,
    string::{String, ToString},
};

use crate::{
    Align, Button, ButtonSize, ButtonVariant, ColorRole, Date, Dialog, Distribution, Field,
    FlexWrap, GlobalId, GroupWidth, InputGroup, Node, SegmentedOption, SegmentedRadioGroup,
    Semantic, TemporalRange, Track,
};

use super::{
    HourCycle, Part, PickerPresentation, PickerState, PickerValue, Problem, TemporalPicker,
    TemporalText, format::Caption,
};

pub(super) const DIALOG_WIDTH: f32 = 336.0;
const ENTRY_HEIGHT: f32 = 34.0;

impl<T: PickerValue> TemporalPicker<T> {
    pub fn render(&self, state: &PickerState<T>) -> Node {
        let body = match self.presentation {
            PickerPresentation::Inline => Node::view()
                .gap(10.0)
                .child(caption(&self.label, ColorRole::Text).bold(true))
                .child(self.editor(state, false)),
            PickerPresentation::Modal => {
                let open = self.enabled && state.open;
                let value = self.format.value(state.value);
                let mut row = Node::view()
                    .gap(5.0)
                    .child(caption(&self.label, ColorRole::Secondary))
                    .child(
                        Node::from(
                            Button::new(self.key, self.action, &value)
                                .trailing(if T::HAS_DATE {
                                    crate::BuiltinIcon::Calendar
                                } else {
                                    crate::BuiltinIcon::Clock
                                })
                                .size(ButtonSize::L)
                                .enabled(self.enabled),
                        )
                        .semantic(Semantic::PickerTrigger { open })
                        .accessible_name(format!("{} · {value}", self.label)),
                    );
                if open {
                    row = row.child(self.dialog(state));
                }
                row
            }
            PickerPresentation::Field => self.field_row(state),
        };
        self.format.direction(body)
    }

    fn dialog(&self, state: &PickerState<T>) -> Dialog {
        Dialog::new(
            GlobalId::new(self.part(Part::Dialog)),
            &self.label,
            self.editor(state, true),
        )
        .scrollable(DIALOG_WIDTH)
        .on_dismiss(self.action)
        .dismiss_on_outside(true)
    }

    fn field_row(&self, state: &PickerState<T>) -> Node {
        let open = self.enabled && state.open;
        let date = state.value.date().map(|date| {
            self.input(
                Part::DateEntry,
                Caption::Date,
                Caption::DateHint,
                state.date_input(),
                self.date_value_text(date),
                state.problem,
            )
        });
        let time = state.value.time().map(|time| {
            self.input(
                Part::TimeEntry,
                Caption::Time,
                if self.format.seconds {
                    Caption::SecondsHint
                } else {
                    Caption::TimeHint
                },
                state.time_input(),
                self.time_value_text(time),
                state.problem,
            )
        });
        let icon = if T::HAS_DATE {
            crate::BuiltinIcon::Calendar
        } else {
            crate::BuiltinIcon::Clock
        };
        let trigger = Node::from(
            Button::icon(self.key, self.action, &self.label, icon)
                .variant(ButtonVariant::Ghost)
                .enabled(self.enabled),
        )
        .height(ENTRY_HEIGHT)
        .width(36.0)
        .semantic(Semantic::PickerTrigger { open });
        let mut label = caption(&self.label, ColorRole::Text)
            .font_size(13.0)
            .bold(true);
        if !(T::HAS_DATE && T::HAS_TIME) {
            let part = if T::HAS_DATE {
                Part::DateEntry
            } else {
                Part::TimeEntry
            };
            label = label.semantic(Semantic::FieldLabelFor(self.part(part)));
        }
        let mut group = InputGroup::new(&self.label).width(GroupWidth::Fill);
        let mut descriptions = alloc::vec::Vec::new();
        for field in date.into_iter().chain(time) {
            let (control, description) = field.height(ENTRY_HEIGHT).control_with_description();
            group = group.child(control.flex(1.0));
            descriptions.extend(description);
        }
        Node::column()
            .gap(5.0)
            .child(label)
            .child(group.child(trigger))
            .children(descriptions)
            .children(open.then(|| self.dialog(state).into()))
    }

    fn editor(&self, state: &PickerState<T>, modal: bool) -> Node {
        let mut editor = self.parts(state, modal, None);
        if modal {
            editor = editor
                .child(
                    Node::from(TemporalText::new(state.draft).format(self.format))
                        .font_size(13.0)
                        .color_role(ColorRole::Secondary),
                )
                .child(self.footer());
        }
        editor
    }

    pub(super) fn parts(
        &self,
        state: &PickerState<T>,
        tabbed: bool,
        range: Option<TemporalRange<Date>>,
    ) -> Node {
        let mut editor = Node::view().gap(12.0);
        if tabbed && T::HAS_DATE && T::HAS_TIME {
            let date = self.part(Part::DatePanel);
            let time = self.part(Part::TimePanel);
            editor = editor.child(
                SegmentedRadioGroup::new(
                    self.part(Part::PanelOptions),
                    self.action,
                    &self.label,
                    [
                        SegmentedOption::new(date, date, self.format.label(Caption::Date)),
                        SegmentedOption::new(time, time, self.format.label(Caption::Time)),
                    ],
                )
                .selected(if state.time_panel { time } else { date })
                .enabled(self.enabled),
            );
        }
        if T::HAS_DATE && (!tabbed || !state.time_panel) {
            editor = editor.child(self.calendar(state, range).child(self.date_field(state)));
        }
        if T::HAS_TIME && (!tabbed || state.time_panel) {
            editor = editor.child(self.clock(state));
        }
        editor
    }

    pub(super) fn footer(&self) -> Node {
        Node::row()
            .gap(7.0)
            .justify_content(Distribution::End)
            .flex_wrap(FlexWrap::Wrap)
            .children([
                self.control(
                    Part::Cancel,
                    self.format.label(Caption::Cancel),
                    false,
                    true,
                ),
                self.control(Part::Apply, self.format.label(Caption::Apply), true, true),
            ])
    }

    pub(super) fn calendar(
        &self,
        state: &PickerState<T>,
        range: Option<TemporalRange<Date>>,
    ) -> Node {
        let day = self.focus_date(state);
        let month = day.first_of_month();
        let title = self.format.digits(format!(
            "{} {}",
            self.format.words().months[usize::from(month.month() - 1)],
            month.year()
        ));
        let heading = Node::row().gap(8.0).align(Align::Center).children([
            self.icon_control(
                Part::Previous,
                crate::BuiltinIcon::ChevronLeft,
                self.format.label(Caption::PreviousMonth),
                self.near_month(day, -1).is_some(),
            ),
            Node::row()
                .flex(1.0)
                .justify_content(Distribution::Center)
                .align(Align::Center)
                .child(
                    Node::label()
                        .text(&title)
                        .bold(true)
                        .font_size(15.0)
                        .semantic(Semantic::Status),
                ),
            self.icon_control(
                Part::Next,
                crate::BuiltinIcon::ChevronRight,
                self.format.label(Caption::NextMonth),
                self.near_month(day, 1).is_some(),
            ),
        ]);
        let weekday_row = grid_row().children((0..7).map(|column| {
            let index = (usize::from(self.first_day as u8) + column) % 7;
            let words = self.format.words();
            Node::view()
                .height(23.0)
                .align(Align::Center)
                .semantic(Semantic::CalendarWeekday)
                .accessible_name(words.weekdays[index])
                .child(caption(words.short_weekdays[index], ColorRole::Secondary))
        }));
        let offset = i32::from(month.weekday().index_from(self.first_day));
        let rows = (0..6).map(|week| {
            grid_row().height(37.0).children((0..7).map(|column| {
                let date = month
                    .checked_add_days(week * 7 + column - offset)
                    .filter(|date| date.month() == month.month());
                date.map_or_else(
                    || {
                        Node::spacer()
                            .height(36.0)
                            .semantic(Semantic::CalendarCell { selected: false })
                    },
                    |date| self.calendar_cell(state, day, date, range),
                )
            }))
        });
        let grid = Node::view()
            .semantic(Semantic::CalendarGrid)
            .accessible_name(&title)
            .gap(3.0)
            .child(weekday_row)
            .children(rows);
        let mut calendar = Node::view().gap(8.0).child(heading).child(grid);
        if let Some(today) = self.today {
            calendar = calendar.child(Node::row().child(self.control(
                Part::Today,
                self.format.label(Caption::Today),
                false,
                self.clamp_date(today) == Some(today),
            )));
        }
        calendar
    }

    pub(super) fn date_field(&self, state: &PickerState<T>) -> Field {
        self.input(
            Part::DateField,
            Caption::Date,
            Caption::DateHint,
            state.date_input(),
            self.date_value_text(state.draft.date().unwrap()),
            state.problem,
        )
    }

    fn calendar_cell(
        &self,
        state: &PickerState<T>,
        active: Date,
        date: Date,
        range: Option<TemporalRange<Date>>,
    ) -> Node {
        let selected = state.draft.date() == Some(date);
        let today = self.today == Some(date);
        let enabled = self.enabled && self.clamp_date(date) == Some(date);
        let label = format!(
            "{}, {}",
            self.format.words().weekdays[date.weekday() as usize],
            self.format.date(date)
        );
        let mut day = Node::from(
            Button::new(
                self.day_key(date),
                self.action,
                self.format.digits(date.day().to_string()),
            )
            .size(ButtonSize::S)
            .variant(if selected {
                ButtonVariant::Primary
            } else {
                ButtonVariant::Ghost
            })
            .enabled(enabled),
        )
        .action_item(u64::from(date.day_number()))
        .height(36.0)
        .opacity(if enabled { 1.0 } else { 0.43 })
        .padding(0.0)
        .justify_content(Distribution::Center)
        .semantic(Semantic::CalendarDay {
            active: active == date,
            today,
        })
        .accessible_name(label);
        if enabled && !selected && range.is_some_and(|range| range.contains(date)) {
            day = day.background_role(ColorRole::AccentSoft);
        }
        if today && !selected {
            day = day.border_role(ColorRole::Accent);
        }
        Node::view()
            .height(36.0)
            .semantic(Semantic::CalendarCell { selected })
            .child(day)
    }

    fn clock(&self, state: &PickerState<T>) -> Node {
        let time = state.draft.time().unwrap();
        let hour = if self.format.cycle == HourCycle::H12 {
            (time.hour() + 11) % 12 + 1
        } else {
            time.hour()
        };
        let mut controls = Node::row()
            .gap(8.0)
            .align(Align::Center)
            .flex_wrap(FlexWrap::Wrap)
            .children([
                self.segment(
                    state,
                    Caption::Hours,
                    hour,
                    Part::EarlierHour,
                    Part::LaterHour,
                ),
                self.segment(
                    state,
                    Caption::Minutes,
                    time.minute(),
                    Part::EarlierMinute,
                    Part::LaterMinute,
                ),
            ]);
        if self.format.seconds {
            controls = controls.child(self.segment(
                state,
                Caption::Seconds,
                time.second(),
                Part::EarlierSecond,
                Part::LaterSecond,
            ));
        }
        if self.format.cycle == HourCycle::H12 {
            let permit = self.other_period(state.draft).is_some();
            controls =
                controls.child(self.control(Part::Period, self.format.period(time), false, permit));
        }
        let mut canonical = format!("{:02}:{:02}", time.hour(), time.minute());
        if self.format.seconds {
            use core::fmt::Write;
            write!(canonical, ":{:02}", time.second()).unwrap();
        }
        Node::view().gap(9.0).child(controls).child(self.input(
            Part::TimeField,
            Caption::Time,
            if self.format.seconds {
                Caption::SecondsHint
            } else {
                Caption::TimeHint
            },
            state.time_input(),
            canonical,
            state.problem,
        ))
    }

    fn segment(
        &self,
        state: &PickerState<T>,
        title: Caption,
        value: u8,
        lower: Part,
        raise: Part,
    ) -> Node {
        let name = self.format.label(title);
        let button = |part, glyph, verb| {
            let enabled = self
                .time_adjustment(self.part(part))
                .and_then(|delta| self.adjust_time(state.draft, delta))
                .is_some();
            self.icon_control(
                part,
                glyph,
                format!("{} · {name}", self.format.label(verb)),
                enabled,
            )
        };
        Node::view()
            .width(62.0)
            .gap(4.0)
            .align(Align::Center)
            .child(caption(name, ColorRole::Secondary))
            .child(button(raise, crate::BuiltinIcon::Plus, Caption::Increase))
            .child(
                Node::label()
                    .text(self.format.digits(format!("{value:02}")))
                    .font_size(22.0)
                    .bold(true),
            )
            .child(button(lower, crate::BuiltinIcon::Minus, Caption::Decrease))
    }

    fn input(
        &self,
        part: Part,
        title: Caption,
        hint: Caption,
        entered: Option<&str>,
        canonical: String,
        problem: Option<Problem>,
    ) -> Field {
        let applies = matches!(
            (part, problem),
            (Part::DateField | Part::DateEntry, Some(Problem::Date))
                | (Part::TimeField | Part::TimeEntry, Some(Problem::Time))
        );
        let error = if applies {
            self.format.label(Caption::Invalid)
        } else if problem == Some(Problem::Bounds) {
            self.format.label(Caption::OutOfRange)
        } else {
            ""
        };
        let entry = matches!(part, Part::DateEntry | Part::TimeEntry);
        let name = if entry && !(T::HAS_DATE && T::HAS_TIME) {
            &self.label
        } else {
            self.format.label(title)
        };
        let date = matches!(part, Part::DateField | Part::DateEntry);
        let hint = if date {
            self.format.date_input_hint()
        } else {
            self.format.label(hint)
        };
        let mut field = Field::new(self.part(part), self.action, name)
            .enabled(self.enabled)
            .value(entered.map_or(canonical, String::from))
            .placeholder(hint)
            .error(error)
            .input_semantic(Semantic::TemporalInput);
        if !entry {
            field = field.help(hint);
        }
        if let Some(pattern) = self.pattern(date) {
            field = field.kind(crate::InputKind::Digits).mask(pattern);
        }
        field
    }

    fn icon_control(
        &self,
        part: Part,
        icon: crate::BuiltinIcon,
        name: impl Into<String>,
        enabled: bool,
    ) -> Node {
        Button::icon(self.part(part), self.action, name, icon)
            .size(ButtonSize::M)
            .variant(ButtonVariant::Secondary)
            .enabled(self.enabled && enabled)
            .into()
    }

    pub(super) fn control(&self, part: Part, title: &str, primary: bool, enabled: bool) -> Node {
        Node::from(
            Button::new(self.part(part), self.action, title)
                .variant(if primary {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .size(ButtonSize::M)
                .enabled(enabled && self.enabled),
        )
    }
}

fn grid_row() -> Node {
    Node::grid()
        .columns([Track::Fr(1.0); 7])
        .gap(3.0)
        .semantic(Semantic::CalendarRow)
}

fn caption(value: &str, color: ColorRole) -> Node {
    Node::label().text(value).font_size(12.0).color_role(color)
}
