#![no_std]

//! Gregorian calendar dates and local clock times. The application supplies the
//! time zone whenever it converts a civil value to an instant.

use core::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateError;

impl fmt::Display for DateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Enter a calendar date as YYYY-MM-DD.")
    }
}

impl core::error::Error for DateError {}

const MONTHS: [u8; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

impl Date {
    pub const MIN: Self = Self {
        year: 1,
        month: 1,
        day: 1,
    };
    pub const MAX: Self = Self {
        year: 9999,
        month: 12,
        day: 31,
    };

    pub const fn new(year: u16, month: u8, day: u8) -> Result<Self, DateError> {
        if year == 0 || year > 9999 || day == 0 || day > days_in_month(year, month) {
            return Err(DateError);
        }
        Ok(Self { year, month, day })
    }

    pub const fn year(self) -> u16 {
        self.year
    }
    pub const fn month(self) -> u8 {
        self.month
    }
    pub const fn day(self) -> u8 {
        self.day
    }
    pub const fn days_in_month(self) -> u8 {
        days_in_month(self.year, self.month)
    }

    pub const fn first_of_month(self) -> Self {
        Self { day: 1, ..self }
    }
    pub const fn last_of_month(self) -> Self {
        Self {
            day: self.days_in_month(),
            ..self
        }
    }

    /// Zero-based day number with 0001-01-01 as day zero.
    pub fn day_number(self) -> u32 {
        let complete_months =
            (1..self.month).map(|month| u32::from(days_in_month(self.year, month)));
        days_before_year(u32::from(self.year))
            + complete_months.sum::<u32>()
            + u32::from(self.day - 1)
    }

    pub fn from_day_number(number: u32) -> Option<Self> {
        if number > Self::MAX.day_number() {
            return None;
        }
        let (mut first, mut after) = (1, 10_000);
        while after - first > 1 {
            let middle = (first + after) / 2;
            if days_before_year(middle) <= number {
                first = middle;
            } else {
                after = middle;
            }
        }
        let year = first as u16;
        let mut day = number - days_before_year(first) + 1;
        for month in 1..=12 {
            let count = u32::from(days_in_month(year, month));
            if day <= count {
                return Self::new(year, month, day as u8).ok();
            }
            day -= count;
        }
        None
    }

    pub fn checked_add_days(self, days: i32) -> Option<Self> {
        Self::from_day_number(self.day_number().checked_add_signed(days)?)
    }

    /// Change months, keeping the same day when the destination month has it.
    pub fn checked_add_months(self, months: i32) -> Option<Self> {
        let month = i32::from(self.year - 1) * 12 + i32::from(self.month - 1);
        let shifted = month.checked_add(months)?;
        if !(0..9999 * 12).contains(&shifted) {
            return None;
        }
        let year = (shifted / 12 + 1) as u16;
        let month = (shifted % 12 + 1) as u8;
        Self::new(year, month, self.day.min(days_in_month(year, month))).ok()
    }

    pub fn weekday(self) -> Weekday {
        Weekday::ALL[self.day_number() as usize % 7]
    }
}

const fn days_in_month(year: u16, month: u8) -> u8 {
    if month == 0 || month > 12 {
        return 0;
    }
    let leap = month == 2
        && year.is_multiple_of(4)
        && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    MONTHS[month as usize - 1] + leap as u8
}

const fn days_before_year(year: u32) -> u32 {
    let previous = year - 1;
    previous * 365 + previous / 4 - previous / 100 + previous / 400
}

fn digits(bytes: &[u8]) -> Option<u16> {
    bytes.iter().try_fold(0, |value, byte| {
        byte.is_ascii_digit()
            .then_some(value * 10 + u16::from(byte.saturating_sub(b'0')))
    })
}

impl FromStr for Date {
    type Err = DateError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let bytes = value.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return Err(DateError);
        }
        Self::new(
            digits(&bytes[..4]).ok_or(DateError)?,
            digits(&bytes[5..7]).ok_or(DateError)? as u8,
            digits(&bytes[8..]).ok_or(DateError)? as u8,
        )
    }
}

impl fmt::Display for Date {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:04}-{:02}-{:02}",
            self.year, self.month, self.day
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Weekday {
    #[default]
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    pub const ALL: [Self; 7] = [
        Self::Monday,
        Self::Tuesday,
        Self::Wednesday,
        Self::Thursday,
        Self::Friday,
        Self::Saturday,
        Self::Sunday,
    ];

    pub const fn index_from(self, first: Self) -> u8 {
        (self as u8 + 7 - first as u8) % 7
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeError;

impl fmt::Display for TimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Enter a clock time as HH:MM or HH:MM:SS.")
    }
}

impl core::error::Error for TimeError {}

impl Time {
    pub const MIDNIGHT: Self = Self(0);
    pub const MAX: Self = Self(86_399);

    pub const fn new(hour: u8, minute: u8) -> Result<Self, TimeError> {
        Self::with_seconds(hour, minute, 0)
    }
    pub const fn with_seconds(hour: u8, minute: u8, second: u8) -> Result<Self, TimeError> {
        if hour > 23 || minute > 59 || second > 59 {
            return Err(TimeError);
        }
        Ok(Self(
            hour as u32 * 3_600 + minute as u32 * 60 + second as u32,
        ))
    }
    pub const fn from_seconds(seconds: u32) -> Option<Self> {
        if seconds <= Self::MAX.0 {
            Some(Self(seconds))
        } else {
            None
        }
    }
    pub const fn seconds(self) -> u32 {
        self.0
    }
    pub const fn hour(self) -> u8 {
        (self.0 / 3_600) as u8
    }
    pub const fn minute(self) -> u8 {
        (self.0 / 60 % 60) as u8
    }
    pub const fn second(self) -> u8 {
        (self.0 % 60) as u8
    }
}

impl FromStr for Time {
    type Err = TimeError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let bytes = value.as_bytes();
        if !matches!(bytes.len(), 5 | 8)
            || bytes[2] != b':'
            || (bytes.len() == 8 && bytes[5] != b':')
        {
            return Err(TimeError);
        }
        let pair = |value| digits(value).map(|value| value as u8).ok_or(TimeError);
        Self::with_seconds(
            pair(&bytes[..2])?,
            pair(&bytes[3..5])?,
            if bytes.len() == 8 {
                pair(&bytes[6..])?
            } else {
                0
            },
        )
    }
}

impl fmt::Display for Time {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:02}:{:02}", self.hour(), self.minute())?;
        if self.second() != 0 {
            write!(formatter, ":{:02}", self.second())?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime {
    pub date: Date,
    pub time: Time,
}

impl DateTime {
    pub const fn new(date: Date, time: Time) -> Self {
        Self { date, time }
    }

    /// Civil seconds since 0001-01-01T00:00, useful for ordering local times.
    pub fn civil_seconds(self) -> u64 {
        u64::from(self.date.day_number()) * 86_400 + u64::from(self.time.seconds())
    }

    pub fn from_civil_seconds(seconds: u64) -> Option<Self> {
        let day = u32::try_from(seconds / 86_400).ok()?;
        Some(Self::new(
            Date::from_day_number(day)?,
            Time::from_seconds((seconds % 86_400) as u32)?,
        ))
    }
}

/// A closed interval. An interval spanning midnight should use `DateTime` endpoints.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TemporalRange<T> {
    start: T,
    end: T,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TemporalRangeError;

impl fmt::Display for TemporalRangeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("The end must be on or after the start.")
    }
}

impl core::error::Error for TemporalRangeError {}

impl<T: Copy + Ord> TemporalRange<T> {
    pub fn new(start: T, end: T) -> Result<Self, TemporalRangeError> {
        if start > end {
            return Err(TemporalRangeError);
        }
        Ok(Self { start, end })
    }

    pub const fn start(self) -> T {
        self.start
    }
    pub const fn end(self) -> T {
        self.end
    }

    pub fn contains(self, value: T) -> bool {
        self.start <= value && value <= self.end
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateTimeError {
    Date,
    Time,
    Separator,
}

impl fmt::Display for DateTimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Date => DateError.fmt(f),
            Self::Time => TimeError.fmt(f),
            Self::Separator => f.write_str("Separate the calendar date and clock time with T."),
        }
    }
}

impl core::error::Error for DateTimeError {}

impl FromStr for DateTime {
    type Err = DateTimeError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (date, time) = value.split_once('T').ok_or(DateTimeError::Separator)?;
        Ok(Self::new(
            date.parse().map_err(|_| DateTimeError::Date)?,
            time.parse().map_err(|_| DateTimeError::Time)?,
        ))
    }
}

impl fmt::Display for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}T{}", self.date, self.time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_arithmetic_preserves_gregorian_boundaries() {
        let leap: Date = "2000-02-29".parse().unwrap();
        assert_eq!(leap.weekday(), Weekday::Tuesday);
        assert_eq!(leap.checked_add_days(1), Date::new(2000, 3, 1).ok());
        assert_eq!(
            Date::new(2024, 1, 31).unwrap().checked_add_months(1),
            Date::new(2024, 2, 29).ok()
        );
        assert_eq!(
            Date::from_day_number(Date::MAX.day_number()),
            Some(Date::MAX)
        );
        assert_eq!(Date::MIN.checked_add_days(-1), None);
        assert_eq!(Date::MAX.checked_add_months(1), None);
        assert!("1900-02-29".parse::<Date>().is_err());
    }

    #[test]
    fn clock_values_have_canonical_civil_round_trips() {
        assert!("24:00".parse::<Time>().is_err());
        assert!("12:60".parse::<Time>().is_err());
        let instant: DateTime = "2026-11-29T23:59:58".parse().unwrap();
        assert_eq!(instant.time.second(), 58);
        assert!("2026-11-29T23:59:58Z".parse::<DateTime>().is_err());
    }
}
