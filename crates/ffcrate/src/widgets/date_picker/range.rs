use alloc::{format, string::String, vec::Vec};

use crate::{
    Action, ActionKind, Align, Button, ButtonSize, Color, ColorRole, Date, DateTime, Dialog,
    Distribution, FlexWrap, Gesture, GesturePhase, GlobalId, Model, Node, SegmentedOption,
    SegmentedRadioGroup, Semantic, TemporalRange, Time, Track, Weekday, WindowCommand,
};

use super::{
    DateTimeFormat, MinuteStep, Part, PickerPresentation, PickerState, PickerValue, TemporalPicker,
    TemporalText, derived_key, focus, format::Caption, view::DIALOG_WIDTH,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Endpoint {
    #[default]
    Start,
    End,
}

impl Endpoint {
    const ALL: [Self; 2] = [Self::Start, Self::End];

    fn part(self) -> Part {
        match self {
            Self::Start => Part::StartEndpoint,
            Self::End => Part::EndEndpoint,
        }
    }

    fn label(self) -> Caption {
        match self {
            Self::Start => Caption::RangeStart,
            Self::End => Caption::RangeEnd,
        }
    }

    fn key(self, key: u64) -> u64 {
        derived_key(key, self.part() as u64)
    }
}

/// Two editors and their last committed inclusive range. Keep one state per window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangePickerState<T> {
    value: TemporalRange<T>,
    start: PickerState<T>,
    end: PickerState<T>,
    active: Endpoint,
    open: bool,
    reversed: bool,
}

impl<T: PickerValue> RangePickerState<T> {
    pub fn new(value: TemporalRange<T>) -> Self {
        Self {
            value,
            start: PickerState::new(value.start()),
            end: PickerState::new(value.end()),
            active: Endpoint::Start,
            open: false,
            reversed: false,
        }
    }

    pub fn value(&self) -> TemporalRange<T> {
        self.value
    }
    pub fn draft(&self) -> (T, T) {
        (self.start.draft(), self.end.draft())
    }
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn set_value(&mut self, value: TemporalRange<T>) {
        *self = Self::new(value);
    }

    pub fn load(model: &Model, window: u64, key: u64, initial: TemporalRange<T>) -> Self {
        let raw = model.get(&format!("temporal-range:{window}:{key}:value"));
        let value = raw
            .split_once('/')
            .and_then(|(a, b)| TemporalRange::new(a.parse().ok()?, b.parse().ok()?).ok())
            .unwrap_or(initial);
        Self {
            value,
            start: PickerState::load(model, window, Endpoint::Start.key(key), value.start()),
            end: PickerState::load(model, window, Endpoint::End.key(key), value.end()),
            active: if model.get(&format!("temporal-range:{window}:{key}:end")) == "1" {
                Endpoint::End
            } else {
                Endpoint::Start
            },
            open: model.get(&format!("temporal-range:{window}:{key}:open")) == "1",
            reversed: model.get(&format!("temporal-range:{window}:{key}:reversed")) == "1",
        }
    }

    pub fn store(&self, model: &mut Model, window: u64, key: u64) {
        self.start.store(model, window, Endpoint::Start.key(key));
        self.end.store(model, window, Endpoint::End.key(key));
        model.set(
            format!("temporal-range:{window}:{key}:value"),
            format!("{}/{}", self.value.start(), self.value.end()),
        );
        for (field, value) in [
            ("end", self.active == Endpoint::End),
            ("open", self.open),
            ("reversed", self.reversed),
        ] {
            model.set(
                format!("temporal-range:{window}:{key}:{field}"),
                if value { "1" } else { "" },
            );
        }
    }

    fn side(&self, side: Endpoint) -> &PickerState<T> {
        match side {
            Endpoint::Start => &self.start,
            Endpoint::End => &self.end,
        }
    }

    fn side_mut(&mut self, side: Endpoint) -> &mut PickerState<T> {
        match side {
            Endpoint::Start => &mut self.start,
            Endpoint::End => &mut self.end,
        }
    }
}

/// Edit both endpoints with one shared calendar and clock.
pub struct TemporalRangePicker<T>(TemporalPicker<T>);

pub type DateRangePicker = TemporalRangePicker<Date>;
pub type TimeRangePicker = TemporalRangePicker<Time>;
pub type DateTimeRangePicker = TemporalRangePicker<DateTime>;

impl<T: PickerValue> TemporalRangePicker<T> {
    pub fn new(key: u64, action: u64, label: impl Into<String>) -> Self {
        Self(TemporalPicker::new(key, action, label))
    }
    pub fn presentation(self, value: PickerPresentation) -> Self {
        Self(self.0.presentation(value))
    }
    pub fn modal(self) -> Self {
        Self(self.0.modal())
    }
    pub fn format(self, value: DateTimeFormat) -> Self {
        Self(self.0.format(value))
    }
    pub fn masked_input(self, enabled: bool) -> Self {
        Self(self.0.masked_input(enabled))
    }
    pub fn first_weekday(self, value: Weekday) -> Self {
        Self(self.0.first_weekday(value))
    }
    pub fn minute_step(self, value: MinuteStep) -> Self {
        Self(self.0.minute_step(value))
    }
    pub fn today(self, value: Date) -> Self {
        Self(self.0.today(value))
    }
    pub fn min(self, value: T) -> Self {
        Self(self.0.min(value))
    }
    pub fn max(self, value: T) -> Self {
        Self(self.0.max(value))
    }
    pub fn enabled(self, value: bool) -> Self {
        Self(self.0.enabled(value))
    }

    fn endpoint(&self, side: Endpoint) -> TemporalPicker<T> {
        let mut picker = self.0.clone();
        picker.key = side.key(self.0.key);
        picker.presentation = PickerPresentation::Inline;
        picker
    }

    fn focus_editor(
        &self,
        state: &RangePickerState<T>,
        window: u64,
        commands: &mut Vec<WindowCommand>,
    ) {
        let picker = self.endpoint(state.active);
        let editing = state.side(state.active);
        let target = if editing.time_panel {
            picker.part(Part::TimeField)
        } else {
            picker.day_key(picker.focus_date(editing))
        };
        focus(commands, window, target);
    }

    /// Apply a scene action. Changes are committed together and only if both endpoints are valid.
    pub fn update(
        &self,
        state: &mut RangePickerState<T>,
        action: &Action,
        commands: &mut Vec<WindowCommand>,
    ) -> bool {
        let picker = &self.0;
        if !picker.enabled || action.id != picker.action {
            return false;
        }
        let modal = picker.presentation == PickerPresentation::Modal;
        let press = action.kind == ActionKind::Press;
        if modal && press && action.target == picker.key {
            state.set_value(state.value);
            state.open = true;
            self.focus_editor(state, action.window, commands);
            return true;
        }
        if modal && !state.open {
            return false;
        }
        if modal
            && press
            && [picker.part(Part::Cancel), picker.part(Part::Dialog)].contains(&action.target)
        {
            state.set_value(state.value);
            focus(commands, action.window, picker.key);
            return true;
        }
        if modal && press && action.target == picker.part(Part::Apply) {
            if let Some(range) = self.candidate(state, true, action.window, commands) {
                state.set_value(range);
                focus(commands, action.window, picker.key);
            }
            return true;
        }
        if matches!(action.kind, ActionKind::Press | ActionKind::ItemPress)
            && let Some(side) = Endpoint::ALL
                .into_iter()
                .find(|side| side.key(picker.key) == action.target)
        {
            state.active = side;
            if modal {
                self.focus_editor(state, action.window, commands);
            }
            return true;
        }
        let date_only = T::HAS_DATE && !T::HAS_TIME;
        if date_only
            && let Some(side) = Endpoint::ALL
                .into_iter()
                .find(|&side| self.endpoint(side).part(Part::DateField) == action.target)
        {
            if press {
                state.active = side;
                return true;
            }
            if matches!(action.kind, ActionKind::Change | ActionKind::Submit) {
                state.active = side;
            }
        }
        let side = state.active;
        let endpoint = self.endpoint(side);
        let before_focus = commands.len();
        if !endpoint.update(state.side_mut(side), action, commands) {
            return false;
        }
        if date_only && side == Endpoint::Start {
            let day = endpoint.focus_date(&state.start);
            let entered = action.kind == ActionKind::Submit
                && action.target == endpoint.part(Part::DateField)
                && state.start.problem.is_none();
            let picked = (action.kind == ActionKind::ItemPress
                && action.target == endpoint.day_key(day)
                && action.item == Some(u64::from(day.day_number())))
                || (press
                    && action.target == endpoint.part(Part::Today)
                    && endpoint.today == Some(day));
            if entered || picked {
                if state.end.draft() < state.start.draft() {
                    state.end = PickerState::new(state.start.draft());
                }
                state.end.focus_date = state.start.draft().date();
                state.active = Endpoint::End;
                if picked {
                    commands.truncate(before_focus);
                    self.focus_editor(state, action.window, commands);
                } else {
                    focus(
                        commands,
                        action.window,
                        self.endpoint(Endpoint::End).part(Part::DateField),
                    );
                }
            }
        }
        if let Some(value) = self.candidate(state, false, action.window, commands)
            && !modal
        {
            state.value = value;
        }
        true
    }

    fn candidate(
        &self,
        state: &mut RangePickerState<T>,
        report: bool,
        window: u64,
        commands: &mut Vec<WindowCommand>,
    ) -> Option<TemporalRange<T>> {
        let mut values = [state.start.draft(), state.end.draft()];
        for (index, side) in Endpoint::ALL.into_iter().enumerate() {
            let picker = self.endpoint(side);
            let editor = state.side_mut(side);
            match picker.candidate(editor) {
                Ok(value) => values[index] = value,
                Err(problem) => {
                    if report {
                        editor.problem = Some(problem);
                        picker.focus_problem(editor, problem, window, commands);
                        state.active = side;
                    }
                    state.reversed = false;
                    return None;
                }
            }
        }
        let value = TemporalRange::new(values[0], values[1]).ok();
        state.reversed = value.is_none();
        if report && state.reversed {
            state.active = Endpoint::End;
            self.focus_editor(state, window, commands);
        }
        value
    }

    pub fn render(&self, state: &RangePickerState<T>) -> Node {
        let picker = &self.0;
        let modal = picker.presentation == PickerPresentation::Modal;
        let format = picker.format;
        let mut root = Node::view().gap(10.0).child(
            Node::label()
                .text(&picker.label)
                .font_size(13.0)
                .bold(!modal)
                .color_role(if modal {
                    ColorRole::Secondary
                } else {
                    ColorRole::Text
                }),
        );
        if modal {
            root = root.child(self.control(state));
        } else {
            root = root.child(self.editor(state, false));
        }
        format.direction(root)
    }

    /// Render a modal picker's trigger without a surrounding label for joined controls.
    pub fn control(&self, state: &RangePickerState<T>) -> Node {
        let picker = &self.0;
        let open = picker.enabled && state.open;
        let text = range_label(state.value, picker.format);
        let trigger = Node::from(
            Button::new(picker.key, picker.action, &text)
                .trailing(if T::HAS_DATE {
                    crate::BuiltinIcon::Calendar
                } else {
                    crate::BuiltinIcon::Clock
                })
                .size(ButtonSize::L)
                .enabled(picker.enabled),
        )
        .semantic(Semantic::PickerTrigger { open })
        .accessible_name(format!("{} · {text}", picker.label))
        .children(open.then(|| {
            Node::from(
                Dialog::new(
                    GlobalId::new(picker.part(Part::Dialog)),
                    &picker.label,
                    self.editor(state, true),
                )
                .scrollable(DIALOG_WIDTH)
                .on_dismiss(picker.action)
                .dismiss_on_outside(true),
            )
        }));
        picker.format.direction(trigger)
    }

    fn editor(&self, state: &RangePickerState<T>, modal: bool) -> Node {
        let picker = &self.0;
        let active = state.side(state.active);
        let dates = state
            .start
            .draft()
            .date()
            .zip(state.end.draft().date())
            .and_then(|(start, end)| TemporalRange::new(start, end).ok());
        let mut view = Node::view().gap(12.0);
        if T::HAS_DATE && !T::HAS_TIME {
            view = view
                .child(self.date_fields(state))
                .child(self.endpoint(state.active).calendar(active, dates));
        } else {
            let choices = Node::from(
                SegmentedRadioGroup::new(
                    picker.part(Part::EndpointOptions),
                    picker.action,
                    &picker.label,
                    Endpoint::ALL.map(|side| {
                        let key = side.key(picker.key);
                        let value = picker.format.value(state.side(side).draft());
                        let text = format!("{} · {}", picker.format.label(side.label()), value);
                        SegmentedOption::new(key, key, text)
                    }),
                )
                .selected(state.active.key(picker.key))
                .enabled(picker.enabled),
            )
            .flex_wrap(FlexWrap::Wrap)
            .flex_shrink(1.0);
            view = view
                .child(choices)
                .child(self.endpoint(state.active).parts(active, modal, dates));
        }
        if state.reversed {
            view = view.child(
                Node::label()
                    .text(picker.format.label(Caption::RangeOrder))
                    .font_size(13.0)
                    .wrap(true)
                    .color_role(ColorRole::Danger)
                    .semantic(Semantic::Status),
            );
        }
        if modal {
            view = view.child(picker.footer());
        }
        view
    }

    fn date_fields(&self, state: &RangePickerState<T>) -> Node {
        let picker = &self.0;
        let endpoint = |side| {
            let (input, description) = self
                .endpoint(side)
                .date_field(state.side(side))
                .help("")
                .control_with_description();
            let input = input
                .accessible_name(picker.format.label(side.label()))
                .background_role(if state.active == side {
                    ColorRole::Selection
                } else {
                    ColorRole::Field
                })
                .on_gesture(Gesture::TAP, GesturePhase::Ended, picker.action);
            let input = if description.is_none() {
                input.border(Color::TRANSPARENT)
            } else {
                input
            };
            (input, description)
        };
        let (start, start_description) = endpoint(Endpoint::Start);
        let (end, end_description) = endpoint(Endpoint::End);
        Node::column()
            .gap(4.0)
            .child(
                Node::grid()
                    .columns([Track::Fr(1.0), Track::Pixels(22.0), Track::Fr(1.0)])
                    .align_items(Align::Center)
                    .padding(3.0)
                    .radius(9.0)
                    .background_role(ColorRole::Field)
                    .border_role(ColorRole::Border)
                    .semantic(Semantic::Group)
                    .accessible_name(&picker.label)
                    .child(start)
                    .child(
                        Node::row().justify_content(Distribution::Center).child(
                            Node::label()
                                .text("–")
                                .font_size(14.0)
                                .color_role(ColorRole::Secondary),
                        ),
                    )
                    .child(end),
            )
            .children([start_description, end_description].into_iter().flatten())
    }
}

fn range_label<T: PickerValue>(range: TemporalRange<T>, format: DateTimeFormat) -> String {
    let start = format.value(range.start());
    if range.start() == range.end() {
        start
    } else {
        format!("{start} – {}", format.value(range.end()))
    }
}

/// Render the endpoints as typed time markup and a visible range delimiter.
pub struct TemporalRangeText<T>(TemporalRange<T>, DateTimeFormat);

impl<T: PickerValue> TemporalRangeText<T> {
    pub fn new(value: TemporalRange<T>) -> Self {
        Self(value, DateTimeFormat::default())
    }
    pub fn format(mut self, format: DateTimeFormat) -> Self {
        self.1 = format;
        self
    }
}

impl<T: PickerValue> From<TemporalRangeText<T>> for Node {
    fn from(TemporalRangeText(range, format): TemporalRangeText<T>) -> Self {
        format.direction(
            Node::row()
                .gap(6.0)
                .align(Align::Center)
                .flex_wrap(FlexWrap::Wrap)
                .child(TemporalText::new(range.start()).format(format))
                .child(Node::label().text("–"))
                .child(TemporalText::new(range.end()).format(format)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;

    fn timing(value: &str) -> DateTime {
        value.parse().unwrap()
    }

    #[test]
    fn a_date_range_has_two_inline_fields_and_advances_the_calendar_to_the_end() {
        let date = |value: &str| value.parse::<Date>().unwrap();
        let original = TemporalRange::new(date("2026-11-26"), date("2026-11-27")).unwrap();
        let picker = DateRangePicker::new(50, 51, "Period")
            .modal()
            .masked_input(true)
            .format(DateTimeFormat::default().date_style(crate::DateStyle::DayMonthYear));
        let first = picker.endpoint(Endpoint::Start);
        let last = picker.endpoint(Endpoint::End);
        let mut state = RangePickerState::new(original);
        let mut commands = Vec::new();
        assert!(picker.update(
            &mut state,
            &Action::new(50, 51, ActionKind::Press),
            &mut commands
        ));

        let view = picker.editor(&state, true);
        let fields = &view.children[0].children[0];
        assert_eq!(
            fields.tracks,
            [Track::Fr(1.0), Track::Pixels(22.0), Track::Fr(1.0)]
        );
        assert_eq!(fields.children[0].text, "26.11.2026");
        assert_eq!(fields.children[1].children[0].text, "–");
        assert_eq!(fields.children[2].text, "27.11.2026");
        fn inputs(node: &Node) -> usize {
            usize::from(node.kind() == crate::NodeKind::Input)
                + node.children.iter().map(inputs).sum::<usize>()
        }
        assert_eq!(inputs(&view), 2);

        let start = date("2026-12-04");
        let mut pick = Action::new(first.day_key(start), 51, ActionKind::ItemPress);
        pick.item = Some(u64::from(start.day_number()));
        assert!(picker.update(&mut state, &pick, &mut commands));
        assert_eq!(state.value(), original);
        assert_eq!(state.active, Endpoint::End);
        assert_eq!(last.focus_date(&state.end), start);
        assert!(
            matches!(commands.last(), Some(WindowCommand::FocusWidget { target, .. }) if *target == last.day_key(start))
        );

        let end = date("2026-12-11");
        pick.target = last.day_key(end);
        pick.item = Some(u64::from(end.day_number()));
        assert!(picker.update(&mut state, &pick, &mut commands));
        let apply = Action::new(picker.0.part(Part::Apply), 51, ActionKind::Press);
        assert!(picker.update(&mut state, &apply, &mut commands));
        assert_eq!(state.value(), TemporalRange::new(start, end).unwrap());
    }

    #[test]
    fn either_date_range_field_accepts_masked_text_and_enter_advances_start() {
        let initial: Date = "2026-11-26".parse().unwrap();
        let picker = DateRangePicker::new(50, 51, "Period")
            .masked_input(true)
            .format(DateTimeFormat::default().date_style(crate::DateStyle::DayMonthYear));
        let mut state = RangePickerState::new(TemporalRange::new(initial, initial).unwrap());
        let mut commands = Vec::new();
        let end = picker.endpoint(Endpoint::End).part(Part::DateField);
        let mut edit = Action::new(end, 51, ActionKind::Change);
        edit.value = "02122026".into();
        assert!(picker.update(&mut state, &edit, &mut commands));
        assert_eq!(state.active, Endpoint::End);
        let start = picker.endpoint(Endpoint::Start).part(Part::DateField);
        edit.target = start;
        edit.value = "29112026".into();
        assert!(picker.update(&mut state, &edit, &mut commands));
        assert_eq!(state.active, Endpoint::Start);
        assert!(picker.update(
            &mut state,
            &Action::new(start, 51, ActionKind::Submit),
            &mut commands
        ));
        assert_eq!(state.active, Endpoint::End);
        assert_eq!(state.value().start().to_string(), "2026-11-29");
        assert_eq!(state.value().end().to_string(), "2026-12-02");
        assert!(
            matches!(commands.last(), Some(WindowCommand::FocusWidget { target, .. }) if *target == end)
        );
    }

    #[test]
    fn a_modal_range_keeps_its_committed_value_until_both_endpoints_validate() {
        let original =
            TemporalRange::new(timing("2026-11-24T19:00"), timing("2026-11-25T07:00")).unwrap();
        let picker = DateTimeRangePicker::new(40, 41, "Shift")
            .modal()
            .minute_step(MinuteStep::FIFTEEN);
        let end = picker.endpoint(Endpoint::End);
        let mut state = RangePickerState::new(original);
        let mut commands = Vec::new();
        let action = |target, kind, value: &str| {
            let mut event = Action::new(target, 41, kind);
            event.value = value.into();
            event
        };
        let mut send = |state: &mut RangePickerState<DateTime>, target, kind, value: &str| {
            assert!(picker.update(state, &action(target, kind, value), &mut commands));
        };
        send(&mut state, 40, ActionKind::Press, "");
        send(&mut state, end.key, ActionKind::Press, "");
        send(
            &mut state,
            end.part(Part::DateField),
            ActionKind::Change,
            "2026-11-24",
        );
        send(
            &mut state,
            end.part(Part::TimeField),
            ActionKind::Change,
            "18:00",
        );
        send(
            &mut state,
            picker.0.part(Part::Apply),
            ActionKind::Press,
            "",
        );
        assert!(state.reversed);
        assert!(state.is_open());
        assert_eq!(state.value(), original);
        send(
            &mut state,
            end.part(Part::TimeField),
            ActionKind::Change,
            "20:03",
        );
        send(
            &mut state,
            picker.0.part(Part::Apply),
            ActionKind::Press,
            "",
        );
        assert!(state.is_open());
        assert_eq!(state.value(), original);
        send(
            &mut state,
            end.part(Part::TimeField),
            ActionKind::Change,
            "20:15",
        );
        send(
            &mut state,
            picker.0.part(Part::Apply),
            ActionKind::Press,
            "",
        );
        assert!(!state.is_open());
        assert_eq!(state.value().end(), timing("2026-11-24T20:15"));

        send(&mut state, 40, ActionKind::Press, "");
        send(&mut state, end.key, ActionKind::Press, "");
        send(
            &mut state,
            end.part(Part::TimeField),
            ActionKind::Change,
            "22:15",
        );
        let mut model = Model::default();
        state.store(&mut model, 3, 40);
        let mut restored = RangePickerState::load(&model, 3, 40, original);
        assert_eq!(restored, state);
        send(
            &mut restored,
            picker.0.part(Part::Dialog),
            ActionKind::Press,
            "escape",
        );
        assert_eq!(restored.draft().1, timing("2026-11-24T20:15"));
    }
}
