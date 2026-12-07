use core::fmt;

pub use ffcrate::{Date, DateError};

/// Inclusive date range. A missing endpoint leaves that side unrestricted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DateRange {
    start: Option<Date>,
    end: Option<Date>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeError {
    StartDate,
    EndDate,
    Order,
}

impl fmt::Display for RangeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StartDate | Self::EndDate => DateError.fmt(formatter),
            Self::Order => formatter.write_str("The end date must be on or after the start date."),
        }
    }
}

impl core::error::Error for RangeError {}

impl DateRange {
    pub fn new(start: Option<Date>, end: Option<Date>) -> Result<Self, RangeError> {
        if start.zip(end).is_some_and(|(start, end)| start > end) {
            return Err(RangeError::Order);
        }
        Ok(Self { start, end })
    }

    pub fn parse(start: &str, end: &str) -> Result<Self, RangeError> {
        let date = |value: &str| match value.trim() {
            "" => Ok(None),
            text => text.parse().map(Some),
        };
        Self::new(
            date(start).map_err(|_| RangeError::StartDate)?,
            date(end).map_err(|_| RangeError::EndDate)?,
        )
    }

    pub fn contains(self, date: Date) -> bool {
        self.start.is_none_or(|start| start <= date) && self.end.is_none_or(|end| date <= end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_checks_leap_days_and_inclusive_endpoints() {
        assert!("1900-02-29".parse::<Date>().is_err());
        assert!("2000-02-29".parse::<Date>().is_ok());
        assert!("é000-01-01".parse::<Date>().is_err());
        let range = DateRange::parse("2026-11-18", "2026-11-20").unwrap();
        for day in [18, 19, 20] {
            assert!(range.contains(Date::new(2026, 11, day).unwrap()));
        }
        assert!(!range.contains(Date::new(2026, 11, 21).unwrap()));
        assert_eq!(
            DateRange::parse("2026-11-20", "2026-11-18"),
            Err(RangeError::Order)
        );
    }
}
