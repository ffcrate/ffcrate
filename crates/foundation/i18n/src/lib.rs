#![no_std]
//! Format UI copy independently of the renderer. Locale selection is explicit,
//! so a window or a server request can use its own language.

extern crate alloc;
#[cfg(any(feature = "system", test))]
extern crate std;

use alloc::{
    borrow::Cow,
    format,
    string::{String, ToString},
};

#[cfg(feature = "system")]
mod system;
#[cfg(feature = "system")]
pub use system::system_locale;

/// The base reading direction of an interface or a paragraph.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TextDirection {
    #[default]
    Ltr,
    Rtl,
}

impl TextDirection {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ltr => "ltr",
            Self::Rtl => "rtl",
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Plural {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Date(ffcrate_temporal::Date);

impl Date {
    pub fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        ffcrate_temporal::Date::new(year, month, day).ok().map(Self)
    }
}

impl From<ffcrate_temporal::Date> for Date {
    fn from(date: ffcrate_temporal::Date) -> Self {
        Self(date)
    }
}

impl Locale {
    /// Resolve a language tag or a POSIX locale to a supported translation.
    pub fn from_tag(tag: &str) -> Option<Self> {
        let tag = tag.trim().split(['.', '@']).next()?;
        let mut fields = tag.split(['-', '_']);
        let language = fields.next()?;
        if tag.len() > 255
            || fields.clone().any(|field| {
                field.is_empty()
                    || field.len() > 8
                    || !field.bytes().all(|byte| byte.is_ascii_alphanumeric())
            })
        {
            return None;
        }
        if language.eq_ignore_ascii_case("zh") {
            let mut simplified = None;
            let mut traditional_region = false;
            for field in fields.take_while(|field| field.len() != 1) {
                if field.eq_ignore_ascii_case("Hans") {
                    simplified = Some(true);
                } else if field.eq_ignore_ascii_case("Hant") {
                    simplified = Some(false);
                } else if ["TW", "HK", "MO"]
                    .iter()
                    .any(|region| field.eq_ignore_ascii_case(region))
                {
                    traditional_region = true;
                }
            }
            return simplified
                .unwrap_or(!traditional_region)
                .then_some(Self::ZhHans);
        }
        if language.eq_ignore_ascii_case("iw") {
            return Some(Self::He);
        }
        Self::ALL
            .iter()
            .copied()
            .find(|locale| language.eq_ignore_ascii_case(locale.tag()))
    }

    /// Match an ordered list of platform language preferences.
    pub fn choose<'a>(tags: impl IntoIterator<Item = &'a str>, fallback: Self) -> Self {
        tags.into_iter()
            .find_map(Self::from_tag)
            .unwrap_or(fallback)
    }

    /// Match supported languages in an HTTP Accept-Language header, honoring q-values.
    pub fn accept_language(header: &str, fallback: Self) -> Self {
        let mut best = (0.0, fallback);
        for preference in header.split(',') {
            let mut parts = preference.split(';');
            let Some(locale) = parts.next().and_then(Self::from_tag) else {
                continue;
            };
            let quality = parts
                .find_map(|parameter| {
                    let (name, value) = parameter.trim().split_once('=')?;
                    name.eq_ignore_ascii_case("q")
                        .then(|| value.trim().parse::<f32>().unwrap_or(0.0))
                })
                .unwrap_or(1.0);
            if quality > best.0 && quality <= 1.0 {
                best = (quality, locale);
            }
        }
        best.1
    }

    /// CLDR cardinal categories for integers in the supported locales.
    pub fn cardinal(self, count: i64) -> Plural {
        let n = count.unsigned_abs();
        match self {
            Self::Ar if n == 0 => Plural::Zero,
            Self::Ar | Self::He if n == 2 => Plural::Two,
            Self::Ar if matches!(n % 100, 3..=10) => Plural::Few,
            Self::Ar if matches!(n % 100, 11..=99) => Plural::Many,
            Self::Ru if n % 10 == 1 && n % 100 != 11 => Plural::One,
            Self::Ru if matches!(n % 10, 2..=4) && !matches!(n % 100, 12..=14) => Plural::Few,
            Self::Ru => Plural::Many,
            Self::En | Self::De | Self::Es | Self::Ar | Self::He if n == 1 => Plural::One,
            Self::Es if n > 0 && n % 1_000_000 == 0 => Plural::Many,
            _ => Plural::Other,
        }
    }

    pub fn integer(self, value: i64) -> String {
        self.localize_number(&value.to_string())
    }

    pub fn unsigned(self, value: u64) -> String {
        self.localize_number(&value.to_string())
    }

    pub fn decimal(self, value: f64, digits: u8) -> String {
        let digits = usize::from(digits.min(12));
        self.localize_number(&format!("{value:.digits$}"))
    }

    pub fn percent(self, value: i64) -> String {
        let number = self.integer(value);
        match self {
            Self::Ru | Self::De | Self::Es => format!("{number}\u{00a0}%"),
            Self::Ar => format!("{number}٪\u{061c}"),
            _ => format!("{number}%"),
        }
    }

    pub fn date(self, date: Date) -> String {
        let (year, month, day) = (date.0.year(), date.0.month(), date.0.day());
        match self {
            Self::En => format!("{month}/{day}/{year}"),
            Self::Ru | Self::De => format!("{day:02}.{month:02}.{year}"),
            Self::ZhHans => format!("{year}/{month}/{day}"),
            Self::Es => format!("{day}/{month}/{year}"),
            Self::He => format!("{day}.{month}.{year}"),
            Self::Ar => format!(
                "{}\u{200f}/{}\u{200f}/{}",
                self.digits(day.into()),
                self.digits(month.into()),
                self.digits(year.into())
            ),
        }
    }

    fn localize_number(self, raw: &str) -> String {
        let (whole, fraction) = raw
            .split_once('.')
            .map_or((raw, None), |(a, b)| (a, Some(b)));
        let digits = whole.strip_prefix('-').unwrap_or(whole);
        if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return raw.into();
        }
        let (group, decimal) = match self {
            Self::Ru => ('\u{00a0}', ','),
            Self::De | Self::Es => ('.', ','),
            Self::En | Self::ZhHans | Self::He => (',', '.'),
            Self::Ar => ('٬', '٫'),
        };
        let mut result = String::with_capacity(raw.len() + raw.len() / 3);
        if whole.starts_with('-') {
            if self == Self::Ar {
                result.push('\u{061c}');
            } else if self == Self::He {
                result.push('\u{200e}');
            }
            result.push('-');
        }
        for (index, digit) in digits.bytes().enumerate() {
            if index > 0
                && (digits.len() - index) % 3 == 0
                && (self != Self::Es || digits.len() > 4)
            {
                result.push(group);
            }
            result.push(self.digit(digit));
        }
        if let Some(fraction) = fraction {
            result.push(decimal);
            result.extend(fraction.bytes().map(|digit| self.digit(digit)));
        }
        result
    }

    fn digit(self, digit: u8) -> char {
        if self == Self::Ar {
            "٠١٢٣٤٥٦٧٨٩".chars().nth(usize::from(digit - b'0')).unwrap()
        } else {
            digit.into()
        }
    }

    fn digits(self, number: u16) -> String {
        number
            .to_string()
            .bytes()
            .map(|digit| self.digit(digit))
            .collect()
    }
}

/// A plain message, or alternatives indexed by a cardinal plural category.
#[derive(Clone, Copy, Debug)]
pub enum Message<'a> {
    Text(&'a str),
    Plural(&'a [(Plural, &'a str)]),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FormatError {
    UnknownMessage,
    InvalidTemplate,
    MissingArgument,
    MissingCount,
    MissingPluralFallback,
}

impl core::fmt::Display for FormatError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::UnknownMessage => {
                "message key is missing from the requested and fallback catalogs"
            }
            Self::InvalidTemplate => "message has invalid argument syntax",
            Self::MissingArgument => "message argument is missing",
            Self::MissingCount => "plural message requires a count",
            Self::MissingPluralFallback => "plural message requires an Other form",
        })
    }
}

impl core::error::Error for FormatError {}

pub struct Bundle<'a, K> {
    pub locale: Locale,
    pub messages: &'a [(K, Message<'a>)],
}

/// A set of application messages with a specified fallback locale.
pub struct Catalog<'a, K> {
    pub fallback: Locale,
    pub bundles: &'a [Bundle<'a, K>],
}

impl<'a, K: PartialEq> Catalog<'a, K> {
    /// Choose a locale that the application actually translates, preserving preference order.
    pub fn preferred<'b>(&self, tags: impl IntoIterator<Item = &'b str>) -> Locale {
        tags.into_iter()
            .filter_map(Locale::from_tag)
            .find(|locale| self.bundles.iter().any(|bundle| bundle.locale == *locale))
            .unwrap_or(self.fallback)
    }

    pub fn resolve(&self, locale: Locale, key: &K) -> Option<(Locale, Message<'a>)> {
        let message = |locale| {
            self.bundles
                .iter()
                .find(|bundle| bundle.locale == locale)?
                .messages
                .iter()
                .find(|(id, _)| id == key)
                .map(|(_, message)| (locale, *message))
        };
        message(locale).or_else(|| message(self.fallback))
    }

    /// `{count}` is available in plural messages. Fallback messages use the
    /// grammar and number formatting of the language they were authored in.
    pub fn translate(
        &self,
        locale: Locale,
        key: &K,
        count: Option<i64>,
        arguments: &[(&str, &str)],
    ) -> Result<Cow<'a, str>, FormatError> {
        let (resolved, message) = self
            .resolve(locale, key)
            .ok_or(FormatError::UnknownMessage)?;
        let value;
        let (template, count) = match message {
            Message::Text(text) => (text, None),
            Message::Plural(forms) => {
                let count = count.ok_or(FormatError::MissingCount)?;
                let form = |wanted| forms.iter().find(|(category, _)| *category == wanted);
                let other = form(Plural::Other).ok_or(FormatError::MissingPluralFallback)?;
                value = resolved.integer(count);
                (
                    form(resolved.cardinal(count)).unwrap_or(other).1,
                    Some(value.as_str()),
                )
            }
        };
        expand(template, |name| {
            if name == "count" && count.is_some() {
                count
            } else {
                arguments
                    .iter()
                    .find(|(argument, _)| *argument == name)
                    .map(|(_, value)| *value)
            }
        })
    }
}

/// Substitute named `{arguments}` as plain text. Double braces quote a brace.
pub fn format_message<'a>(
    template: &'a str,
    arguments: &[(&str, &str)],
) -> Result<Cow<'a, str>, FormatError> {
    expand(template, |name| {
        arguments
            .iter()
            .find(|(argument, _)| *argument == name)
            .map(|(_, value)| *value)
    })
}

fn expand<'a, 'b>(
    template: &'a str,
    argument: impl Fn(&str) -> Option<&'b str>,
) -> Result<Cow<'a, str>, FormatError> {
    if !template.contains(['{', '}']) {
        return Ok(Cow::Borrowed(template));
    }
    let mut rest = template;
    let mut result = String::with_capacity(template.len());
    while let Some(index) = rest.find(['{', '}']) {
        result.push_str(&rest[..index]);
        rest = &rest[index..];
        if let Some(remaining) = rest.strip_prefix("{{") {
            result.push('{');
            rest = remaining;
        } else if let Some(remaining) = rest.strip_prefix("}}") {
            result.push('}');
            rest = remaining;
        } else if let Some((name, remaining)) =
            rest.strip_prefix('{').and_then(|str| str.split_once('}'))
        {
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            {
                return Err(FormatError::InvalidTemplate);
            }
            result.push_str(argument(name).ok_or(FormatError::MissingArgument)?);
            rest = remaining;
        } else {
            return Err(FormatError::InvalidTemplate);
        }
    }
    result.push_str(rest);
    Ok(Cow::Owned(result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_negotiation_prefers_a_supported_script_and_quality() {
        assert_eq!(Locale::from_tag("zh_CN.UTF-8"), Some(Locale::ZhHans));
        assert_eq!(Locale::from_tag("zh-Hans-HK"), Some(Locale::ZhHans));
        assert_eq!(Locale::from_tag("zh-TW"), None);
        assert_eq!(Locale::from_tag("es-419"), Some(Locale::Es));
        assert_eq!(Locale::from_tag("ru--RU"), None);
        assert_eq!(
            Locale::accept_language("ja-JP, de-DE;q=0.7, es-419;q=0.9", Locale::En),
            Locale::Es
        );
        assert_eq!(
            Locale::accept_language("ru;q=0, de;q=invalid", Locale::En),
            Locale::En
        );
    }

    #[test]
    fn formats_counts_numbers_and_gregorian_dates() {
        assert_eq!(
            [1, 2, 5, 11, 21, 24, 114].map(|n| Locale::Ru.cardinal(n)),
            [
                Plural::One,
                Plural::Few,
                Plural::Many,
                Plural::Many,
                Plural::One,
                Plural::Few,
                Plural::Many
            ]
        );
        assert_eq!(Locale::ZhHans.cardinal(1), Plural::Other);
        assert_eq!(Locale::Es.cardinal(1_000_000), Plural::Many);
        assert_eq!(Locale::De.decimal(-12345.5, 2), "-12.345,50");
        assert_eq!(Locale::Es.integer(1234), "1234");
        assert_eq!(Locale::Ru.percent(42), "42\u{a0}%");
        assert!(Date::new(2100, 2, 29).is_none());
        assert_eq!(
            Locale::ZhHans.date(Date::new(2028, 2, 29).unwrap()),
            "2028/2/29"
        );
    }

    #[test]
    fn rtl_locales_use_their_own_direction_numbers_and_cardinals() {
        assert_eq!(Locale::from_tag("ar-EG"), Some(Locale::Ar));
        assert_eq!(Locale::from_tag("iw_IL.UTF-8"), Some(Locale::He));
        assert_eq!(Locale::Ar.direction(), TextDirection::Rtl);
        assert_eq!(Locale::He.direction(), TextDirection::Rtl);
        assert_eq!(Locale::En.direction(), TextDirection::Ltr);
        assert_eq!(
            [0, 1, 2, 3, 11, 100, 102, 103].map(|n| Locale::Ar.cardinal(n)),
            [
                Plural::Zero,
                Plural::One,
                Plural::Two,
                Plural::Few,
                Plural::Many,
                Plural::Other,
                Plural::Other,
                Plural::Few,
            ]
        );
        assert_eq!(
            [0, 1, 2, 10].map(|n| Locale::He.cardinal(n)),
            [Plural::Other, Plural::One, Plural::Two, Plural::Other]
        );
        assert_eq!(Locale::Ar.decimal(-1234.5, 1), "\u{061c}-١٬٢٣٤٫٥");
        assert_eq!(
            Locale::Ar.date(Date::new(2028, 2, 29).unwrap()),
            "٢٩\u{200f}/٢\u{200f}/٢٠٢٨"
        );
        assert_eq!(Locale::He.decimal(1234.5, 1), "1,234.5");
    }

    #[test]
    fn fallback_uses_the_source_grammar_and_plain_arguments() {
        let catalog = Catalog {
            fallback: Locale::En,
            bundles: &[Bundle {
                locale: Locale::En,
                messages: &[(
                    0,
                    Message::Plural(&[
                        (Plural::One, "{count} file"),
                        (Plural::Other, "{count} files"),
                    ]),
                )],
            }],
        };
        assert_eq!(
            catalog.translate(Locale::Ru, &0, Some(21), &[]).unwrap(),
            "21 files"
        );
        assert_eq!(
            format_message("{{ {name} }}", &[("name", "<tool>")]).unwrap(),
            "{ <tool> }"
        );
        assert_eq!(
            format_message("Missing {unknown}", &[]),
            Err(FormatError::MissingArgument)
        );
        assert_eq!(
            format_message("Broken {", &[]),
            Err(FormatError::InvalidTemplate)
        );
    }
}
