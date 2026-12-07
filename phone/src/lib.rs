//! International telephone numbers from static region data.
#![no_std]

extern crate alloc;
use alloc::{format, string::String};
use ffcrate_mask::{Pattern, decimal};

mod regions;
pub use regions::COUNTRIES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Country {
    pub iso: &'static str,
    english: &'static str,
    russian: &'static str,
    pub dial: &'static str,
    national_prefix: &'static str,
    leading: &'static str,
    main: bool,
    lengths: &'static [u8],
    pattern: Pattern<'static>,
}

impl Country {
    pub fn find(iso: &str) -> Option<Self> {
        COUNTRIES
            .iter()
            .copied()
            .find(|country| country.iso.eq_ignore_ascii_case(iso))
    }

    pub fn name(self, russian: bool) -> &'static str {
        if russian { self.russian } else { self.english }
    }

    pub fn english_name(self) -> &'static str {
        self.english
    }

    pub fn example_mask(self) -> String {
        self.pattern.as_str().replace('0', "–")
    }

    fn format(self, digits: &str) -> String {
        let value = self.pattern.format_raw(digits);
        // Leave extra digits visible so the editor can report an actual error.
        let mut text = value.text;
        text.push_str(&digits[value.raw.len()..]);
        text
    }

    fn accepts(self, digits: &str) -> bool {
        self.lengths
            .iter()
            .any(|&length| usize::from(length) == digits.len())
    }

    fn strip_local_prefix(self, digits: &str) -> &str {
        if self.accepts(digits) {
            return digits;
        }
        [self.national_prefix, self.dial]
            .into_iter()
            .filter(|prefix| !prefix.is_empty())
            .filter_map(|prefix| digits.strip_prefix(prefix))
            .find(|candidate| self.accepts(candidate))
            .unwrap_or(digits)
    }
}

/// The selected region and digits are independent so two countries can share a dial code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneNumber {
    pub country: Country,
    national: String,
    unknown_international: bool,
}

impl PhoneNumber {
    pub fn read(value: &str, preferred: Country) -> Self {
        let value = value.trim_start();
        let digits = value
            .chars()
            .filter_map(decimal)
            .take(32)
            .collect::<String>();
        let international = if value.starts_with('+') {
            Some(digits.as_str())
        } else if value.starts_with("00") {
            digits.strip_prefix("00")
        } else {
            None
        };
        if let Some(international) = international {
            if let Some(country) = calling_country(international, preferred) {
                Self::national(country, &international[country.dial.len()..])
            } else {
                Self {
                    country: preferred,
                    national: international.into(),
                    unknown_international: true,
                }
            }
        } else {
            Self::national(preferred, preferred.strip_local_prefix(&digits))
        }
    }

    pub fn national(country: Country, value: &str) -> Self {
        Self {
            country,
            national: value.chars().filter_map(decimal).take(32).collect(),
            unknown_international: false,
        }
    }

    pub fn digits(&self) -> &str {
        &self.national
    }

    pub fn is_empty(&self) -> bool {
        self.national.is_empty() && !self.unknown_international
    }

    pub fn display(&self) -> String {
        if self.unknown_international {
            format!("+{}", self.national)
        } else {
            self.country.format(&self.national)
        }
    }

    /// Return a structurally possible E.164 number. This checks dialing code,
    /// national length and nonempty digits. The data cannot confirm ownership.
    pub fn e164(&self) -> Option<String> {
        (!self.unknown_international
            && self.country.accepts(&self.national)
            && self.national.bytes().any(|digit| digit != b'0')
            && self.country.dial.len() + self.national.len() <= 15)
            .then(|| format!("+{}{}", self.country.dial, self.national))
    }
}

fn calling_country(value: &str, preferred: Country) -> Option<Country> {
    COUNTRIES
        .iter()
        .copied()
        .filter_map(|country| {
            let remaining = value.strip_prefix(country.dial)?;
            let direction = country.dial == "7"
                && ((country.iso == "KZ" && remaining.starts_with(['6', '7']))
                    || (country.iso == "RU" && remaining.starts_with(['3', '4', '8', '9'])));
            let explicit = country.iso == preferred.iso;
            let regional = !country.leading.is_empty() && remaining.starts_with(country.leading);
            Some((
                (
                    country.dial.len(),
                    direction || regional,
                    explicit,
                    country.main,
                ),
                country,
            ))
        })
        .max_by_key(|(rank, _)| *rank)
        .map(|(_, country)| country)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn international_paste_and_local_trunks() {
        let ru = Country::find("RU").unwrap();
        let gb = PhoneNumber::read("+44 7400 123456", ru);
        assert_eq!(gb.country.iso, "GB");
        assert_eq!(gb.e164().as_deref(), Some("+447400123456"));
        assert_eq!(
            PhoneNumber::read("07400 123456", gb.country).e164(),
            gb.e164()
        );
        assert_eq!(
            PhoneNumber::read("8 (912) 345-67-89", ru).e164().as_deref(),
            Some("+79123456789")
        );
        assert_eq!(PhoneNumber::read("+7 771 000 9998", ru).country.iso, "KZ");
        assert_eq!(PhoneNumber::read("+44 74", ru).display(), "74");
        assert!(PhoneNumber::read("+999 123", ru).e164().is_none());
    }

    #[test]
    fn shared_dial_code_preserves_explicit_region_and_excess_digits() {
        let ca = Country::find("CA").unwrap();
        assert_eq!(PhoneNumber::read("+1 416 555 0123", ca).country, ca);
        let wrong = PhoneNumber::read("+1 416 555 0123 999", ca);
        assert_eq!(wrong.digits().len(), 13);
        assert!(wrong.e164().is_none());
        assert!(wrong.display().ends_with("999"));
    }
}
