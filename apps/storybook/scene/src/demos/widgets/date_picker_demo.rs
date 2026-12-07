use ffcrate::{
    Action, ActionKind, Align, ColorRole, Date, DatePicker, DateRangePicker, DateTime,
    DateTimeFormat, DateTimePicker, DateTimeRangePicker, Field, FlexWrap, HourCycle, MinuteStep,
    Model, Node, PickerPresentation, PickerState, PickerValue, RangePickerState, TemporalPicker,
    TemporalRange, TemporalRangePicker, TemporalRangeText, TemporalText, Time, TimePicker,
    TimeRangePicker, WindowCommand, mask::Pattern,
};

use crate::{card, catalog::StoryView, label};

const DATE_INLINE: u64 = 65_100;
const DATE_MODAL: u64 = 65_101;
const TIME_INLINE: u64 = 65_102;
const TIME_MODAL: u64 = 65_103;
const BOTH_INLINE: u64 = 65_104;
const BOTH_MODAL: u64 = 65_105;
const DATE_RANGE: u64 = 65_106;
const TIME_RANGE: u64 = 65_107;
const EVENT_RANGE: u64 = 65_108;
const EVENT_RANGE_INLINE: u64 = 65_109;
const MASKED_DATE: u64 = 65_110;
const MASKED_TIME: u64 = 65_111;
const BATCH: u64 = 65_113;
const BATCH_PATTERN: Pattern<'static> = Pattern::new("AA-0000");
const SHIFT_DAY: Date = match Date::new(2026, 11, 24) {
    Ok(day) => day,
    Err(_) => unreachable!(),
};
const SHIFT_TIME: Time = match Time::new(14, 30) {
    Ok(time) => time,
    Err(_) => unreachable!(),
};
const START: DateTime = DateTime::new(SHIFT_DAY, SHIFT_TIME);

fn date_picker(key: u64) -> DatePicker {
    DatePicker::new(
        key,
        key,
        if key == DATE_INLINE {
            "Inline date"
        } else {
            "Choose date in dialog"
        },
    )
    .presentation(presentation(key == DATE_MODAL))
    .min(Date::new(2026, 11, 18).unwrap())
    .max(Date::new(2026, 12, 12).unwrap())
}

fn time_format(key: u64) -> DateTimeFormat {
    DateTimeFormat::default()
        .hour_cycle(HourCycle::H12)
        .seconds(key == TIME_MODAL)
}

fn time_picker(key: u64) -> TimePicker {
    TimePicker::new(
        key,
        key,
        if key == TIME_INLINE {
            "Inline time"
        } else {
            "Choose time in dialog"
        },
    )
    .presentation(presentation(key == TIME_MODAL))
    .minute_step(if key == TIME_INLINE {
        MinuteStep::FIFTEEN
    } else {
        MinuteStep::ONE
    })
    .format(time_format(key))
    .min(Time::new(6, 0).unwrap())
    .max(Time::new(22, 30).unwrap())
}

fn combined_picker(key: u64) -> DateTimePicker {
    DateTimePicker::new(
        key,
        key,
        if key == BOTH_INLINE {
            "Inline date and time"
        } else {
            "Schedule an event"
        },
    )
    .presentation(presentation(key == BOTH_MODAL))
    .minute_step(MinuteStep::FIVE)
    .min(DateTime::new(
        Date::new(2026, 11, 22).unwrap(),
        Time::new(8, 0).unwrap(),
    ))
    .max(DateTime::new(
        Date::new(2026, 12, 8).unwrap(),
        Time::new(18, 0).unwrap(),
    ))
}

fn date_field() -> DatePicker {
    DatePicker::new(MASKED_DATE, MASKED_DATE, "Event date")
        .field()
        .format(DateTimeFormat::default().date_style(ffcrate::DateStyle::DayMonthYear))
}

fn time_field() -> TimePicker {
    TimePicker::new(MASKED_TIME, MASKED_TIME, "Start time").field()
}

fn presentation(modal: bool) -> PickerPresentation {
    if modal {
        PickerPresentation::Modal
    } else {
        PickerPresentation::Inline
    }
}

fn sample<T: PickerValue>(
    cx: &StoryView<'_>,
    picker: TemporalPicker<T>,
    key: u64,
    initial: T,
    format: DateTimeFormat,
) -> Node {
    let state = PickerState::load(cx.model, cx.view.window, key, initial);
    Node::view()
        .width(310.0)
        .flex_shrink(1.0)
        .gap(11.0)
        .child(picker.render(&state))
        .child(
            Node::row()
                .gap(7.0)
                .align(Align::Center)
                .flex_wrap(FlexWrap::Wrap)
                .child(label("Selected", 12.0, ColorRole::Secondary))
                .child(
                    Node::from(TemporalText::new(state.value()).format(format))
                        .font_size(14.0)
                        .bold(true)
                        .color_role(ColorRole::Accent),
                ),
        )
}

fn pair(left: Node, right: Node) -> Node {
    Node::row()
        .align(Align::Start)
        .gap(24.0)
        .flex_wrap(FlexWrap::Wrap)
        .children([left, right])
}

fn days() -> TemporalRange<Date> {
    TemporalRange::new(SHIFT_DAY, SHIFT_DAY.checked_add_days(3).unwrap()).unwrap()
}

fn hours() -> TemporalRange<Time> {
    TemporalRange::new(SHIFT_TIME, Time::new(18, 0).unwrap()).unwrap()
}

fn overnight_event() -> TemporalRange<DateTime> {
    TemporalRange::new(
        DateTime::new(SHIFT_DAY, Time::new(19, 0).unwrap()),
        DateTime::new(
            SHIFT_DAY.checked_add_days(1).unwrap(),
            Time::new(7, 0).unwrap(),
        ),
    )
    .unwrap()
}

fn overnight(key: u64) -> DateTimeRangePicker {
    let picker =
        DateTimeRangePicker::new(key, key, "Overnight event").minute_step(MinuteStep::FIFTEEN);
    if key == EVENT_RANGE {
        picker.modal()
    } else {
        picker
    }
}

fn range_sample<T: PickerValue>(
    cx: &StoryView<'_>,
    picker: TemporalRangePicker<T>,
    key: u64,
    initial: TemporalRange<T>,
) -> Node {
    let state = RangePickerState::load(cx.model, cx.view.window, key, initial);
    Node::view()
        .width(310.0)
        .flex_shrink(1.0)
        .gap(9.0)
        .child(picker.render(&state))
        .child(label("Selected interval", 12.0, ColorRole::Secondary))
        .child(TemporalRangeText::new(state.value()))
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let format = DateTimeFormat::default();
    vec![
        card(
            "Date and time interval",
            "Edit the start and end of an overnight event. Both endpoints are saved together.",
            pair(
                range_sample(cx, overnight(EVENT_RANGE), EVENT_RANGE, overnight_event()),
                range_sample(
                    cx,
                    overnight(EVENT_RANGE_INLINE),
                    EVENT_RANGE_INLINE,
                    overnight_event(),
                ),
            ),
        ),
        card(
            "Date",
            "Choose a day in the calendar, use arrow keys, or type a date.",
            pair(
                sample(cx, date_picker(DATE_INLINE), DATE_INLINE, SHIFT_DAY, format),
                sample(cx, date_picker(DATE_MODAL), DATE_MODAL, SHIFT_DAY, format),
            ),
        ),
        card(
            "Time",
            "The inline clock uses quarter-hour steps. The dialog also edits seconds.",
            pair(
                sample(
                    cx,
                    time_picker(TIME_INLINE),
                    TIME_INLINE,
                    SHIFT_TIME,
                    time_format(TIME_INLINE),
                ),
                sample(
                    cx,
                    time_picker(TIME_MODAL),
                    TIME_MODAL,
                    SHIFT_TIME,
                    time_format(TIME_MODAL),
                ),
            ),
        ),
        card(
            "Date and time",
            "Schedule an event within the permitted window. Apply commits both parts together.",
            pair(
                sample(cx, combined_picker(BOTH_INLINE), BOTH_INLINE, START, format),
                sample(cx, combined_picker(BOTH_MODAL), BOTH_MODAL, START, format),
            ),
        ),
        card(
            "Date range and time range",
            "Use a calendar interval or a pair of times on the same day.",
            pair(
                range_sample(
                    cx,
                    DateRangePicker::new(DATE_RANGE, DATE_RANGE, "Calendar period"),
                    DATE_RANGE,
                    days(),
                ),
                range_sample(
                    cx,
                    TimeRangePicker::new(TIME_RANGE, TIME_RANGE, "Hours")
                        .minute_step(MinuteStep::FIFTEEN)
                        .modal(),
                    TIME_RANGE,
                    hours(),
                ),
            ),
        ),
    ]
}

pub(crate) fn masks(cx: &StoryView<'_>) -> Vec<Node> {
    let format = DateTimeFormat::default();
    let batch = BATCH_PATTERN.apply(cx.model.get(&batch_key(cx.view.window)));
    vec![
        card(
            "Batch code",
            "Enter two letters and four digits. The hyphen appears automatically.",
            Node::column()
                .width(340.0)
                .flex_shrink(1.0)
                .gap(8.0)
                .child(
                    Field::new(BATCH, BATCH, "Batch code")
                        .placeholder("AB-1234")
                        .value(batch.text)
                        .mask(BATCH_PATTERN),
                )
                .child(label(
                    format!(
                        "Raw value · {} · {}",
                        batch.raw,
                        if batch.complete {
                            "Complete"
                        } else {
                            "Incomplete"
                        }
                    ),
                    13.0,
                    ColorRole::Secondary,
                )),
        ),
        card(
            "Masked date and time",
            "Type the digits or choose a value in the picker.",
            pair(
                sample(cx, date_field(), MASKED_DATE, SHIFT_DAY, format),
                sample(cx, time_field(), MASKED_TIME, SHIFT_TIME, format),
            ),
        ),
    ]
}

fn batch_key(window: u64) -> String {
    format!("masks:{window}:batch")
}

fn update_range<T: PickerValue>(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
    picker: TemporalRangePicker<T>,
    value: TemporalRange<T>,
) -> bool {
    let mut state = RangePickerState::load(model, action.window, action.id, value);
    if !picker.update(&mut state, action, commands) {
        return false;
    }
    state.store(model, action.window, action.id);
    true
}

fn update_picker<T: PickerValue>(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
    picker: TemporalPicker<T>,
    value: T,
) -> bool {
    let mut state = PickerState::load(model, action.window, action.id, value);
    if !picker.update(&mut state, action, commands) {
        return false;
    }
    state.store(model, action.window, action.id);
    true
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    match action.id {
        MASKED_DATE => update_picker(model, action, commands, date_field(), SHIFT_DAY),
        MASKED_TIME => update_picker(model, action, commands, time_field(), SHIFT_TIME),
        BATCH if action.kind == ActionKind::Change => {
            model.set(batch_key(action.window), &action.value);
            true
        }
        DATE_INLINE | DATE_MODAL => {
            update_picker(model, action, commands, date_picker(action.id), SHIFT_DAY)
        }
        TIME_INLINE | TIME_MODAL => {
            update_picker(model, action, commands, time_picker(action.id), SHIFT_TIME)
        }
        BOTH_INLINE | BOTH_MODAL => {
            update_picker(model, action, commands, combined_picker(action.id), START)
        }
        DATE_RANGE => update_range(
            model,
            action,
            commands,
            DateRangePicker::new(DATE_RANGE, DATE_RANGE, "Calendar period"),
            days(),
        ),
        TIME_RANGE => update_range(
            model,
            action,
            commands,
            TimeRangePicker::new(TIME_RANGE, TIME_RANGE, "Hours")
                .minute_step(MinuteStep::FIFTEEN)
                .modal(),
            hours(),
        ),
        EVENT_RANGE | EVENT_RANGE_INLINE => update_range(
            model,
            action,
            commands,
            overnight(action.id),
            overnight_event(),
        ),
        _ => false,
    }
}
