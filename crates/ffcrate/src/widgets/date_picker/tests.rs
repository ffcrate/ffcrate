use super::*;

fn date(value: &str) -> Date {
    value.parse().unwrap()
}
fn time(value: &str) -> Time {
    value.parse().unwrap()
}
fn date_time(value: &str) -> DateTime {
    value.parse().unwrap()
}

fn apply<T: PickerValue>(
    picker: &TemporalPicker<T>,
    state: &mut PickerState<T>,
    target: u64,
    kind: ActionKind,
    value: &str,
) -> Vec<WindowCommand> {
    let mut action = Action::new(target, picker.action, kind);
    action.value = value.into();
    let mut commands = Vec::new();
    assert!(picker.update(state, &action, &mut commands));
    commands
}

#[test]
fn masked_field_accepts_complete_text_and_modal_draft_remains_separate() {
    let picker = DatePicker::new(1, 2, "Date")
        .field()
        .format(DateTimeFormat::default().date_style(DateStyle::DayMonthYear));
    let mut state = PickerState::new(date("2026-11-29"));
    let field = picker.part(Part::DateEntry);
    let tree = picker.render(&state);
    let group = tree
        .children
        .iter()
        .find(|node| node.semantic == crate::Semantic::Group)
        .unwrap();
    assert!(group.children.iter().any(|node| node.key == field));
    assert!(group.children.iter().any(|node| node.key == picker.key));
    apply(&picker, &mut state, field, ActionKind::Change, "300");
    assert_eq!(state.value(), date("2026-11-29"));
    assert_eq!(state.date_input(), Some("30.0"));
    apply(&picker, &mut state, field, ActionKind::Change, "30112026");
    assert_eq!(state.value(), date("2026-11-30"));
    apply(&picker, &mut state, picker.key, ActionKind::Press, "");
    apply(
        &picker,
        &mut state,
        picker.part(Part::DateField),
        ActionKind::Change,
        "01.12.2026",
    );
    assert_eq!(state.draft(), date("2026-12-01"));
    assert_eq!(state.value(), date("2026-11-30"));
    apply(
        &picker,
        &mut state,
        picker.part(Part::Apply),
        ActionKind::Press,
        "",
    );
    assert_eq!(state.value(), date("2026-12-01"));
}

#[test]
fn a_combined_dialog_commits_both_parts_and_escape_discards_the_draft() {
    let picker = DateTimePicker::new(1, 2, "Shift")
        .modal()
        .min(date_time("2026-11-28T09:15"))
        .max(date_time("2026-12-02T16:45"))
        .minute_step(MinuteStep::FIFTEEN);
    let initial = date_time("2026-11-29T12:00");
    let mut state = PickerState::new(initial);
    apply(&picker, &mut state, picker.key, ActionKind::Press, "");
    apply(
        &picker,
        &mut state,
        picker.part(Part::DateField),
        ActionKind::Change,
        "2026-12-02",
    );
    apply(
        &picker,
        &mut state,
        picker.part(Part::TimeField),
        ActionKind::Change,
        "18:00",
    );
    apply(
        &picker,
        &mut state,
        picker.part(Part::Apply),
        ActionKind::Press,
        "",
    );
    assert_eq!(state.value(), initial);
    assert_eq!(state.problem, Some(Problem::Bounds));
    assert!(state.is_open());
    apply(
        &picker,
        &mut state,
        picker.part(Part::Dialog),
        ActionKind::Press,
        "escape",
    );
    assert_eq!(state.draft(), initial);
    assert!(!state.is_open());
    apply(&picker, &mut state, picker.key, ActionKind::Press, "");
    apply(
        &picker,
        &mut state,
        picker.part(Part::DateField),
        ActionKind::Change,
        "2026-12-02",
    );
    apply(
        &picker,
        &mut state,
        picker.part(Part::TimeField),
        ActionKind::Change,
        "15:30",
    );
    assert_eq!(state.value(), initial);
    assert_eq!(state.draft(), date_time("2026-12-02T15:30"));
    apply(
        &picker,
        &mut state,
        picker.part(Part::Apply),
        ActionKind::Press,
        "",
    );
    assert_eq!(state.value(), date_time("2026-12-02T15:30"));
    assert!(!state.is_open());
}

#[test]
fn navigating_the_calendar_moves_focus_and_scrolls_across_a_month_without_selecting() {
    let picker = DatePicker::new(1, 2, "Day")
        .min(date("2026-11-28"))
        .max(date("2026-12-02"));
    let mut state = PickerState::new(date("2026-11-30"));
    let start = picker.day_key(state.value());
    let next = date("2026-12-01");
    let commands = apply(&picker, &mut state, start, ActionKind::Key, "ArrowRight");
    assert_eq!(state.focus_date, Some(next));
    assert_eq!(state.value(), date("2026-11-30"));
    assert!(
        matches!(commands.as_slice(), [WindowCommand::FocusWidget { target, .. }] if *target == picker.day_key(next))
    );
    let mut selection = Action::new(picker.day_key(next), picker.action, ActionKind::ItemPress);
    selection.item = Some(u64::from(next.day_number()));
    assert!(picker.update(&mut state, &selection, &mut Vec::new()));
    assert_eq!(state.value(), next);
    let last = date("2026-12-02");
    apply(
        &picker,
        &mut state,
        picker.day_key(next),
        ActionKind::Key,
        "End",
    );
    assert_eq!(state.focus_date, Some(last));
}

#[test]
fn inline_time_accepts_localized_digits_and_does_not_commit_off_step() {
    let picker = TimePicker::new(4, 5, "Clock")
        .minute_step(MinuteStep::FIFTEEN)
        .min(time("06:01"))
        .max(time("14:48"));
    let mut state = PickerState::new(time("13:00"));
    apply(
        &picker,
        &mut state,
        picker.part(Part::TimeField),
        ActionKind::Change,
        "١٤:٣٠",
    );
    assert_eq!(state.value(), time("14:30"));
    apply(
        &picker,
        &mut state,
        picker.part(Part::TimeField),
        ActionKind::Change,
        "14:31",
    );
    apply(
        &picker,
        &mut state,
        picker.part(Part::TimeField),
        ActionKind::Submit,
        "14:31",
    );
    assert_eq!(state.value(), time("14:30"));
    assert_eq!(state.problem, Some(Problem::Bounds));
    apply(
        &picker,
        &mut state,
        picker.part(Part::LaterMinute),
        ActionKind::Press,
        "",
    );
    assert_eq!(state.value(), time("14:45"));
    assert_eq!(state.problem, None);
}

#[test]
fn switching_period_preserves_minutes_and_respects_bounds() {
    let picker = TimePicker::new(4, 5, "Clock")
        .format(DateTimeFormat::default().hour_cycle(HourCycle::H12))
        .min(time("06:00"));
    let mut state = PickerState::new(time("14:30"));
    apply(
        &picker,
        &mut state,
        picker.part(Part::Period),
        ActionKind::Press,
        "",
    );
    assert_eq!(state.value(), time("14:30"));
    state.set_value(time("18:30"));
    apply(
        &picker,
        &mut state,
        picker.part(Part::Period),
        ActionKind::Press,
        "",
    );
    assert_eq!(state.value(), time("06:30"));
}

#[test]
fn saving_picker_state_keeps_an_unfinished_draft_scoped_to_one_window() {
    let picker = TimePicker::new(4, 5, "Clock").modal();
    let initial = time("12:00");
    let mut state = PickerState::new(initial);
    apply(&picker, &mut state, picker.key, ActionKind::Press, "");
    apply(
        &picker,
        &mut state,
        picker.part(Part::TimeField),
        ActionKind::Change,
        "",
    );
    let mut model = Model::default();
    state.store(&mut model, 1, picker.key);
    assert_eq!(PickerState::load(&model, 1, picker.key, initial), state);
    assert_eq!(
        PickerState::load(&model, 2, picker.key, initial),
        PickerState::new(initial)
    );
}

#[cfg(feature = "web")]
#[test]
fn calendar_projection_uses_one_tab_stop_and_machine_readable_temporal_markup() {
    let picked = date("2026-11-29");
    let calendar = DatePicker::new(1, 2, "Day")
        .today(picked)
        .render(&PickerState::new(picked));
    let root = crate::view! {
        <View>
            {calendar}
            <DateText value={picked}/>
        </View>
    };
    let html = crate::web::Dom::new(&root).html();
    assert_eq!(html.matches("tabindex=\"0\"").count(), 1);
    for token in [
        "role=\"grid\"",
        "role=\"row\"",
        "aria-current=\"date\"",
        "<time",
        "datetime=\"2026-11-29\"",
    ] {
        assert!(html.contains(token), "{token}");
    }
}
