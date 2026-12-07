use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::{fmt::Display, str::FromStr};

use crate::{Action, ActionKind, Date, DateTime, Model, Time, Weekday, WindowCommand};

mod format;
mod range;
#[cfg(test)]
mod tests;
mod view;

pub use format::{
    DateStyle, DateText, DateTimeFormat, DateTimeText, HourCycle, TemporalText, TimeText,
};
pub use range::{
    DateRangePicker, DateTimeRangePicker, RangePickerState, TemporalRangePicker, TemporalRangeText,
    TimeRangePicker,
};

mod sealed {
    pub trait Sealed {}
    impl Sealed for crate::Date {}
    impl Sealed for crate::Time {}
    impl Sealed for crate::DateTime {}
}

/// Civil types accepted by the pickers and temporal labels.
pub trait PickerValue: sealed::Sealed + Copy + Ord + Display + FromStr {
    const HAS_DATE: bool;
    const HAS_TIME: bool;
    fn date(self) -> Option<Date>;
    fn time(self) -> Option<Time>;
    fn with_date(self, date: Date) -> Self;
    fn with_time(self, time: Time) -> Self;
}

impl PickerValue for Date {
    const HAS_DATE: bool = true;
    const HAS_TIME: bool = false;
    fn date(self) -> Option<Date> {
        Some(self)
    }
    fn time(self) -> Option<Time> {
        None
    }
    fn with_date(self, date: Date) -> Self {
        date
    }
    fn with_time(self, _: Time) -> Self {
        self
    }
}

impl PickerValue for Time {
    const HAS_DATE: bool = false;
    const HAS_TIME: bool = true;
    fn date(self) -> Option<Date> {
        None
    }
    fn time(self) -> Option<Time> {
        Some(self)
    }
    fn with_date(self, _: Date) -> Self {
        self
    }
    fn with_time(self, time: Time) -> Self {
        time
    }
}

impl PickerValue for DateTime {
    const HAS_DATE: bool = true;
    const HAS_TIME: bool = true;
    fn date(self) -> Option<Date> {
        Some(self.date)
    }
    fn time(self) -> Option<Time> {
        Some(self.time)
    }
    fn with_date(self, date: Date) -> Self {
        Self::new(date, self.time)
    }
    fn with_time(self, time: Time) -> Self {
        Self::new(self.date, time)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PickerPresentation {
    #[default]
    Inline,
    Modal,
    /// Plain editable fields with a button opening the same modal editor.
    Field,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MinuteStep(u8);

impl Default for MinuteStep {
    fn default() -> Self {
        Self::ONE
    }
}

impl MinuteStep {
    pub const ONE: Self = Self(1);
    pub const FIVE: Self = Self(5);
    pub const FIFTEEN: Self = Self(15);

    pub const fn new(minutes: u8) -> Option<Self> {
        if minutes != 0 && 60_u8.is_multiple_of(minutes) {
            Some(Self(minutes))
        } else {
            None
        }
    }

    pub const fn minutes(self) -> u8 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Problem {
    Date,
    Time,
    Bounds,
}

/// Committed value and transient editor state. Store one instance per picker and window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerState<T> {
    value: T,
    draft: T,
    open: bool,
    time_panel: bool,
    focus_date: Option<Date>,
    date_input: Option<String>,
    time_input: Option<String>,
    problem: Option<Problem>,
}

impl<T: PickerValue> PickerState<T> {
    pub fn new(value: T) -> Self {
        Self {
            value,
            draft: value,
            open: false,
            time_panel: !T::HAS_DATE,
            focus_date: value.date(),
            date_input: None,
            time_input: None,
            problem: None,
        }
    }

    pub fn value(&self) -> T {
        self.value
    }
    pub fn draft(&self) -> T {
        self.draft
    }
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn date_input(&self) -> Option<&str> {
        self.date_input.as_deref()
    }
    pub fn time_input(&self) -> Option<&str> {
        self.time_input.as_deref()
    }
    pub fn set_value(&mut self, value: T) {
        *self = Self::new(value);
    }
    pub fn close(&mut self) {
        *self = Self::new(self.value);
    }

    pub fn load(model: &Model, window: u64, key: u64, initial: T) -> Self {
        let get = |field| model.get(&format!("temporal:{window}:{key}:{field}"));
        let value = get("value").parse().unwrap_or(initial);
        Self {
            value,
            draft: get("draft").parse().unwrap_or(value),
            open: get("open") == "1",
            time_panel: !T::HAS_DATE || (T::HAS_TIME && get("time-panel") == "1"),
            focus_date: get("focus").parse().ok().or_else(|| value.date()),
            date_input: get("date-input").strip_prefix(':').map(String::from),
            time_input: get("time-input").strip_prefix(':').map(String::from),
            problem: match get("problem") {
                "date" => Some(Problem::Date),
                "time" => Some(Problem::Time),
                "bounds" => Some(Problem::Bounds),
                _ => None,
            },
        }
    }

    pub fn store(&self, model: &mut Model, window: u64, key: u64) {
        let mut set = |field, value| model.set(format!("temporal:{window}:{key}:{field}"), value);
        set("value", self.value.to_string());
        set("draft", self.draft.to_string());
        set("open", if self.open { "1" } else { "" }.into());
        set("time-panel", if self.time_panel { "1" } else { "" }.into());
        set(
            "focus",
            self.focus_date
                .map_or_else(String::new, |date| date.to_string()),
        );
        set(
            "date-input",
            self.date_input
                .as_ref()
                .map_or_else(String::new, |text| format!(":{text}")),
        );
        set(
            "time-input",
            self.time_input
                .as_ref()
                .map_or_else(String::new, |text| format!(":{text}")),
        );
        set(
            "problem",
            match self.problem {
                Some(Problem::Date) => "date",
                Some(Problem::Time) => "time",
                Some(Problem::Bounds) => "bounds",
                None => "",
            }
            .into(),
        );
    }
}

/// A calendar, clock or combined editor. Modal editors keep a draft until Apply.
#[derive(Clone)]
pub struct TemporalPicker<T> {
    key: u64,
    action: u64,
    label: String,
    presentation: PickerPresentation,
    format: DateTimeFormat,
    first_day: Weekday,
    step: MinuteStep,
    today: Option<Date>,
    min: Option<T>,
    max: Option<T>,
    enabled: bool,
    mask_input: bool,
}

pub type DatePicker = TemporalPicker<Date>;
pub type TimePicker = TemporalPicker<Time>;
pub type DateTimePicker = TemporalPicker<DateTime>;

#[derive(Clone, Copy)]
enum Part {
    Dialog,
    Previous,
    Next,
    Today,
    DateField,
    TimeField,
    DatePanel,
    TimePanel,
    EarlierHour,
    LaterHour,
    EarlierMinute,
    LaterMinute,
    EarlierSecond,
    LaterSecond,
    Period,
    Apply,
    Cancel,
    StartEndpoint,
    EndEndpoint,
    DateEntry,
    TimeEntry,
    PanelOptions,
    EndpointOptions,
}

impl<T: PickerValue> TemporalPicker<T> {
    pub fn new(key: u64, action: u64, label: impl Into<String>) -> Self {
        assert!(
            key != 0 && action != 0,
            "A picker needs a stable key and action"
        );
        Self {
            key,
            action,
            label: label.into(),
            presentation: PickerPresentation::Inline,
            format: DateTimeFormat::default(),
            first_day: Weekday::Monday,
            step: MinuteStep::ONE,
            today: None,
            min: None,
            max: None,
            enabled: true,
            mask_input: false,
        }
    }

    pub fn presentation(mut self, value: PickerPresentation) -> Self {
        self.presentation = value;
        self
    }
    pub fn modal(self) -> Self {
        self.presentation(PickerPresentation::Modal)
    }
    pub fn field(self) -> Self {
        self.presentation(PickerPresentation::Field)
            .masked_input(true)
    }
    pub fn masked_input(mut self, enabled: bool) -> Self {
        self.mask_input = enabled;
        self
    }
    pub fn format(mut self, value: DateTimeFormat) -> Self {
        self.format = value;
        self
    }
    pub fn first_weekday(mut self, value: Weekday) -> Self {
        self.first_day = value;
        self
    }
    pub fn minute_step(mut self, value: MinuteStep) -> Self {
        self.step = value;
        self
    }
    pub fn today(mut self, value: Date) -> Self {
        self.today = Some(value);
        self
    }
    pub fn min(mut self, value: T) -> Self {
        self.min = Some(value);
        self
    }
    pub fn max(mut self, value: T) -> Self {
        self.max = Some(value);
        self
    }
    pub fn enabled(mut self, value: bool) -> Self {
        self.enabled = value;
        self
    }

    /// Process input at the scene's update entry point. `state.value()` changes
    /// immediately inline and only after a valid Apply in a modal.
    pub fn update(
        &self,
        state: &mut PickerState<T>,
        action: &Action,
        commands: &mut Vec<WindowCommand>,
    ) -> bool {
        if !self.enabled || action.id != self.action {
            return false;
        }
        let target = action.target;
        if self.presentation != PickerPresentation::Inline {
            if action.kind == ActionKind::Press && target == self.key {
                state.close();
                state.open = true;
                let key = if T::HAS_DATE {
                    self.day_key(self.focus_date(state))
                } else {
                    self.part(Part::TimeField)
                };
                focus(commands, action.window, key);
                return true;
            }
            if !state.open
                && (self.presentation != PickerPresentation::Field
                    || (target != self.part(Part::DateEntry)
                        && target != self.part(Part::TimeEntry)))
            {
                return false;
            }
        }
        match action.kind {
            ActionKind::Press
                if target == self.part(Part::Cancel) || target == self.part(Part::Dialog) =>
            {
                state.close();
                focus(commands, action.window, self.key);
            }
            ActionKind::Press if target == self.part(Part::Apply) => {
                if self.accept(state, true) {
                    state.value = state.draft;
                    state.close();
                    focus(commands, action.window, self.key);
                } else if let Some(problem) = state.problem {
                    self.focus_problem(state, problem, action.window, commands);
                }
            }
            ActionKind::Press | ActionKind::ItemPress
                if target == self.part(Part::TimePanel) && T::HAS_TIME =>
            {
                state.time_panel = true;
                focus(commands, action.window, self.part(Part::TimeField));
            }
            ActionKind::Press | ActionKind::ItemPress
                if target == self.part(Part::DatePanel) && T::HAS_DATE =>
            {
                state.time_panel = false;
                focus(
                    commands,
                    action.window,
                    self.day_key(self.focus_date(state)),
                );
            }
            ActionKind::Press if T::HAS_DATE && target == self.part(Part::Today) => {
                if let Some(date) = self.today
                    && self.choose_date(state, date)
                {
                    focus(commands, action.window, self.day_key(date));
                }
            }
            ActionKind::Press
                if T::HAS_DATE
                    && (target == self.part(Part::Previous) || target == self.part(Part::Next)) =>
            {
                let step = if target == self.part(Part::Previous) {
                    -1
                } else {
                    1
                };
                state.focus_date = self
                    .near_month(self.focus_date(state), step)
                    .or(state.focus_date);
            }
            ActionKind::ItemPress if T::HAS_DATE => {
                let Some(date) = action
                    .item
                    .and_then(|item| u32::try_from(item).ok())
                    .and_then(Date::from_day_number)
                else {
                    return false;
                };
                if target != self.day_key(date) {
                    return false;
                }
                if self.choose_date(state, date) {
                    focus(commands, action.window, target);
                }
            }
            ActionKind::Key if T::HAS_DATE && target == self.day_key(self.focus_date(state)) => {
                let day = self.focus_date(state);
                let current = i32::from(day.weekday().index_from(self.first_day));
                let next = match action.value.as_str() {
                    "ArrowLeft" => day.checked_add_days(-1),
                    "ArrowRight" => day.checked_add_days(1),
                    "ArrowUp" => day.checked_add_days(-7),
                    "ArrowDown" => day.checked_add_days(7),
                    "Home" => day.checked_add_days(-current),
                    "End" => day.checked_add_days(6 - current),
                    "PageUp" => self.near_month(day, -1),
                    "PageDown" => self.near_month(day, 1),
                    _ => return false,
                };
                if let Some(next) = next.and_then(|date| self.clamp_date(date)) {
                    state.focus_date = Some(next);
                    focus(commands, action.window, self.day_key(next));
                }
            }
            ActionKind::Change if T::HAS_DATE && self.is_date_input(target) => {
                state.date_input = Some(self.edited_input(&action.value, true));
                self.accept(state, false);
            }
            ActionKind::Change if T::HAS_TIME && self.is_time_input(target) => {
                state.time_input = Some(self.edited_input(&action.value, false));
                self.accept(state, false);
            }
            ActionKind::Submit if self.is_date_input(target) || self.is_time_input(target) => {
                if self.accept(state, true) {
                    state.date_input = None;
                    state.time_input = None;
                } else if let Some(problem) = state.problem
                    && state.open
                {
                    self.focus_problem(state, problem, action.window, commands);
                }
            }
            ActionKind::Press if T::HAS_TIME => {
                let next =
                    if target == self.part(Part::Period) && self.format.cycle == HourCycle::H12 {
                        self.other_period(state.draft)
                    } else {
                        let Some(delta) = self.time_adjustment(target) else {
                            return false;
                        };
                        self.adjust_time(state.draft, delta)
                    };
                if let Some(next) = next {
                    state.draft = state.draft.with_time(next);
                    state.time_input = None;
                    self.accept(state, false);
                }
            }
            _ => return false,
        }
        true
    }

    fn part(&self, part: Part) -> u64 {
        self.derived_key(part as u64)
    }
    fn is_date_input(&self, target: u64) -> bool {
        target == self.part(Part::DateField) || target == self.part(Part::DateEntry)
    }
    fn is_time_input(&self, target: u64) -> bool {
        target == self.part(Part::TimeField) || target == self.part(Part::TimeEntry)
    }

    fn pattern(&self, date: bool) -> Option<crate::mask::Pattern<'static>> {
        use crate::mask::*;
        self.mask_input
            .then_some(match (date, self.format.date_style, self.format.seconds) {
                (true, DateStyle::DayMonthYear, _) => DAY_MONTH_YEAR,
                (true, _, _) => ISO_DATE,
                (false, _, true) => HOURS_MINUTES_SECONDS,
                (false, _, false) => HOURS_MINUTES,
            })
    }

    fn edited_input(&self, text: &str, date: bool) -> String {
        self.pattern(date).map_or_else(
            || text.chars().take(32).collect(),
            |mask| mask.apply(text).text,
        )
    }

    // ISO is the default edit format even when display labels are localized.
    pub fn date_value_text(&self, date: Date) -> String {
        if self.format.date_style == DateStyle::DayMonthYear {
            format!("{:02}.{:02}.{:04}", date.day(), date.month(), date.year())
        } else {
            date.to_string()
        }
    }

    pub fn time_value_text(&self, time: Time) -> String {
        if self.format.seconds {
            format!(
                "{:02}:{:02}:{:02}",
                time.hour(),
                time.minute(),
                time.second()
            )
        } else {
            format!("{:02}:{:02}", time.hour(), time.minute())
        }
    }
    fn day_key(&self, date: Date) -> u64 {
        self.derived_key(64 + u64::from(date.day_number()))
    }

    fn derived_key(&self, salt: u64) -> u64 {
        derived_key(self.key, salt)
    }

    fn focus_date(&self, state: &PickerState<T>) -> Date {
        let day = state
            .focus_date
            .or_else(|| state.draft.date())
            .or(self.today)
            .unwrap_or(Date::MIN);
        self.clamp_date(day).unwrap_or(day)
    }

    fn clamp_date(&self, date: Date) -> Option<Date> {
        let mut low = self.min.and_then(PickerValue::date).unwrap_or(Date::MIN);
        let mut high = self.max.and_then(PickerValue::date).unwrap_or(Date::MAX);
        if T::HAS_TIME && self.time_window(Some(low)).is_none() {
            low = low.checked_add_days(1)?;
        }
        if T::HAS_TIME && self.time_window(Some(high)).is_none() {
            high = high.checked_add_days(-1)?;
        }
        (low <= high).then(|| date.clamp(low, high))
    }

    fn near_month(&self, date: Date, step: i32) -> Option<Date> {
        let target = date.checked_add_months(step)?;
        let valid = self.clamp_date(target)?;
        (valid.first_of_month() == target.first_of_month()).then_some(valid)
    }

    fn date_in_value(&self, value: T, date: Date) -> Option<T> {
        if self.clamp_date(date) != Some(date) {
            return None;
        }
        let value = value.with_date(date);
        if let Some(previous) = value.time() {
            let (low, high) = self.time_window(Some(date))?;
            let preferred = previous.seconds().clamp(low, high);
            let second = self
                .floor_time(preferred)
                .filter(|n| *n >= low)
                .or_else(|| self.ceil_time(preferred).filter(|n| *n <= high))?;
            Some(value.with_time(Time::from_seconds(second)?))
        } else {
            Some(value)
        }
    }

    fn choose_date(&self, state: &mut PickerState<T>, date: Date) -> bool {
        let Some(value) = self.date_in_value(state.draft, date) else {
            return false;
        };
        state.draft = value;
        state.date_input = None;
        state.focus_date = Some(date);
        self.accept(state, false);
        true
    }

    fn allowed(&self, value: T) -> bool {
        self.min.is_none_or(|min| value >= min)
            && self.max.is_none_or(|max| value <= max)
            && value.time().is_none_or(|time| {
                time.minute().is_multiple_of(self.step.0)
                    && (self.format.seconds || time.second() == 0)
            })
    }

    fn candidate(&self, state: &PickerState<T>) -> Result<T, Problem> {
        let mut value = state.draft;
        if let Some(raw) = &state.date_input {
            if self
                .pattern(true)
                .is_some_and(|mask| !mask.apply(raw).complete)
            {
                return Err(Problem::Date);
            }
            let digits = parse_digits(raw);
            let date = if self.format.date_style == DateStyle::DayMonthYear {
                let mut parts = digits.trim().split('.');
                let day = parts.next().and_then(|part| part.parse().ok());
                let month = parts.next().and_then(|part| part.parse().ok());
                let year = parts.next().and_then(|part| part.parse().ok());
                match (day, month, year, parts.next()) {
                    (Some(day), Some(month), Some(year), None) => Date::new(year, month, day),
                    _ => return Err(Problem::Date),
                }
            } else {
                digits.trim().parse()
            }
            .map_err(|_| Problem::Date)?;
            value = self.date_in_value(value, date).ok_or(Problem::Bounds)?;
        }
        if let Some(raw) = &state.time_input {
            if self
                .pattern(false)
                .is_some_and(|mask| !mask.apply(raw).complete)
                && !(self.format.seconds && raw.len() == 5)
            {
                return Err(Problem::Time);
            }
            value = value.with_time(
                parse_digits(raw)
                    .trim()
                    .parse()
                    .map_err(|_| Problem::Time)?,
            );
        }
        if self.allowed(value) {
            Ok(value)
        } else {
            Err(Problem::Bounds)
        }
    }

    fn accept(&self, state: &mut PickerState<T>, report_error: bool) -> bool {
        match self.candidate(state) {
            Ok(value) => {
                if value.date() != state.draft.date() {
                    state.focus_date = value.date();
                }
                state.draft = value;
                if !state.open {
                    state.value = value;
                }
                state.problem = None;
                true
            }
            Err(problem) => {
                state.problem = (report_error || state.problem.is_some()).then_some(problem);
                false
            }
        }
    }

    fn focus_problem(
        &self,
        state: &mut PickerState<T>,
        problem: Problem,
        window: u64,
        commands: &mut Vec<WindowCommand>,
    ) {
        let time = match problem {
            Problem::Time => true,
            Problem::Date => false,
            Problem::Bounds => T::HAS_TIME && (state.time_panel || state.time_input.is_some()),
        };
        state.time_panel = time;
        focus(
            commands,
            window,
            self.part(if time {
                Part::TimeField
            } else {
                Part::DateField
            }),
        );
    }

    fn ceil_time(&self, seconds: u32) -> Option<u32> {
        let step = u32::from(self.step.0) * 60;
        let result = if self.format.seconds && (seconds / 60).is_multiple_of(u32::from(self.step.0))
        {
            seconds
        } else {
            seconds.div_ceil(step) * step
        };
        (result <= Time::MAX.seconds()).then_some(result)
    }

    fn floor_time(&self, seconds: u32) -> Option<u32> {
        if seconds > Time::MAX.seconds() {
            return None;
        }
        let step = u32::from(self.step.0) * 60;
        let minute = seconds / step * step;
        Some(if self.format.seconds {
            seconds.min(minute + 59)
        } else {
            minute
        })
    }

    fn time_window(&self, date: Option<Date>) -> Option<(u32, u32)> {
        let bound = |value: T| {
            (value.date() == date)
                .then(|| value.time())
                .flatten()
                .map(Time::seconds)
        };
        let low = self.ceil_time(self.min.and_then(bound).unwrap_or(0))?;
        let high = self.floor_time(self.max.and_then(bound).unwrap_or(Time::MAX.seconds()))?;
        (low <= high).then_some((low, high))
    }

    fn time_adjustment(&self, key: u64) -> Option<i32> {
        let minutes = i32::from(self.step.0) * 60;
        [
            (Part::EarlierHour, -3_600),
            (Part::LaterHour, 3_600),
            (Part::EarlierMinute, -minutes),
            (Part::LaterMinute, minutes),
            (Part::EarlierSecond, -1),
            (Part::LaterSecond, 1),
        ]
        .into_iter()
        .find(|(part, _)| self.part(*part) == key)
        .map(|(_, delta)| delta)
    }

    fn other_period(&self, value: T) -> Option<Time> {
        let time = value.time()?;
        let next = Time::from_seconds((time.seconds() + 43_200) % 86_400)?;
        self.allowed(value.with_time(next)).then_some(next)
    }

    fn adjust_time(&self, value: T, delta: i32) -> Option<Time> {
        let previous = value.time()?.seconds();
        let (low, high) = self.time_window(value.date())?;
        let desired = (previous as i32 + delta).clamp(low as i32, high as i32) as u32;
        let next = if delta > 0 {
            self.ceil_time(desired)?
        } else {
            self.floor_time(desired)?
        };
        (next != previous && (low..=high).contains(&next))
            .then(|| Time::from_seconds(next))
            .flatten()
    }
}

pub(crate) fn derived_key(key: u64, salt: u64) -> u64 {
    (key.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(17)
        ^ (salt + 1).wrapping_mul(0x517c_c1b7_2722_0a95))
        | (1 << 63)
}

fn parse_digits(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            let unicode = u32::from(ch);
            for start in [0x660, 0x6f0, 0xff10] {
                if (start..start + 10).contains(&unicode) {
                    return char::from_u32(u32::from('0') + unicode - start).unwrap();
                }
            }
            ch
        })
        .collect()
}

fn focus(commands: &mut Vec<WindowCommand>, window: u64, target: u64) {
    commands.push(WindowCommand::FocusWidget {
        window,
        target,
        select_all: false,
    });
}
