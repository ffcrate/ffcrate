//! Progressive text masks. Zero is a decimal digit, A a letter, * a letter
//! or digit. Backslash escapes a literal. Literals are added as slots fill.
#![no_std]

extern crate alloc;
use alloc::string::String;
use core::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pattern<'a>(&'a str);

pub const ISO_DATE: Pattern<'static> = Pattern::new("0000-00-00");
pub const DAY_MONTH_YEAR: Pattern<'static> = Pattern::new("00.00.0000");
pub const HOURS_MINUTES: Pattern<'static> = Pattern::new("00:00");
pub const HOURS_MINUTES_SECONDS: Pattern<'static> = Pattern::new("00:00:00");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Masked {
    pub text: String,
    pub raw: String,
    pub complete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub text: String,
    /// UTF-8 byte offset in `text`.
    pub caret: usize,
}

enum Token {
    Digit,
    Letter,
    Alphanumeric,
    Literal(char),
}

impl Token {
    fn accept(&self, value: char) -> Option<char> {
        match self {
            Self::Digit => decimal(value),
            Self::Letter => value.is_alphabetic().then_some(value),
            Self::Alphanumeric => {
                decimal(value).or_else(|| value.is_alphanumeric().then_some(value))
            }
            Self::Literal(_) => None,
        }
    }
}

impl<'a> Pattern<'a> {
    pub const fn new(pattern: &'a str) -> Self {
        Self(pattern)
    }

    pub const fn as_str(self) -> &'a str {
        self.0
    }

    fn tokens(self) -> impl Iterator<Item = Token> {
        let mut chars = self.0.chars();
        core::iter::from_fn(move || {
            Some(match chars.next()? {
                '\\' => Token::Literal(chars.next().unwrap_or('\\')),
                '0' => Token::Digit,
                'A' => Token::Letter,
                '*' => Token::Alphanumeric,
                c => Token::Literal(c),
            })
        })
    }

    /// Normalize an input buffer which can already contain the mask's literals.
    pub fn apply(self, value: &str) -> Masked {
        if let Some(clock) = self.complete_short_hour(value) {
            self.format(&clock, true)
        } else {
            self.format(value, true)
        }
    }

    /// Format raw slot values. A value equal to a mask literal still fills a slot.
    pub fn format_raw(self, value: &str) -> Masked {
        self.format(value, false)
    }

    fn format(self, value: &str, consume_literals: bool) -> Masked {
        let mut output = Masked {
            text: String::new(),
            raw: String::new(),
            complete: true,
        };
        let mut literal = String::new();
        let mut chars = value.chars().peekable();
        for token in self.tokens() {
            if let Token::Literal(c) = token {
                literal.push(c);
                if consume_literals && chars.peek() == Some(&c) {
                    chars.next();
                }
                continue;
            }
            let Some(c) = chars.find_map(|c| token.accept(c)) else {
                output.complete = false;
                break;
            };
            output.text.push_str(&literal);
            literal.clear();
            output.text.push(c);
            output.raw.push(c);
        }
        if output.complete && !output.raw.is_empty() {
            output.text.push_str(&literal);
        }
        output
    }

    pub fn replace(self, text: &str, range: Range<usize>, replacement: &str) -> Edit {
        let start = boundary(text, range.start);
        let end = boundary(text, range.end.max(start));
        if start == 0 && end == text.len() {
            if let Some(clock) = self.complete_short_hour(replacement) {
                let text = self.format(&clock, true).text;
                return Edit {
                    caret: text.len(),
                    text,
                };
            }
            let pasted = self.format(replacement, true);
            if pasted.text == replacement {
                return Edit {
                    caret: pasted.text.len(),
                    text: pasted.text,
                };
            }
        }
        let current = self.apply(text).raw;
        let mut candidate = self.apply(&text[..start]).raw;
        let resume = self.apply(&text[..end]).raw.len();
        candidate.push_str(replacement);
        let caret = self.format_raw(&candidate).text.len();
        candidate.push_str(&current[resume..]);
        let text = self.format_raw(&candidate).text;
        Edit {
            caret: boundary(&text, caret),
            text,
        }
    }

    fn complete_short_hour(self, value: &str) -> Option<String> {
        let fields = match self {
            HOURS_MINUTES => 1,
            HOURS_MINUTES_SECONDS => 2,
            _ => return None,
        };
        let (hour, tail) = value.split_once(':')?;
        if hour.chars().count() != 1
            || !hour.chars().all(|ch| decimal(ch).is_some())
            || tail.split(':').count() != fields
            || !tail.split(':').all(|field| {
                field.chars().count() == 2 && field.chars().all(|ch| decimal(ch).is_some())
            })
        {
            return None;
        }
        let mut clock = String::from("0");
        clock.push_str(value);
        Some(clock)
    }

    /// Delete the nearest editable character when the adjacent character is a literal.
    pub fn erase(self, text: &str, caret: usize, backwards: bool) -> Edit {
        let caret = boundary(text, caret);
        let ranges = if backwards {
            text[..caret].char_indices().count()
        } else {
            text[caret..].chars().count()
        };
        let mut edge = caret;
        for _ in 0..ranges {
            let range = if backwards {
                edge = text[..edge]
                    .char_indices()
                    .next_back()
                    .map_or(0, |(at, _)| at);
                edge..caret
            } else {
                edge += text[edge..].chars().next().map_or(0, char::len_utf8);
                caret..edge
            };
            let edit = self.replace(text, range, "");
            if edit.text != text {
                return edit;
            }
        }
        Edit {
            text: String::from(text),
            caret,
        }
    }
}

fn boundary(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// Normalize common decimal keyboards whose digits use a different script.
pub fn decimal(value: char) -> Option<char> {
    let code = u32::from(value);
    [0x30, 0x660, 0x6f0, 0x966, 0xff10]
        .into_iter()
        .find_map(|zero| {
            (zero..zero + 10)
                .contains(&code)
                .then(|| char::from_u32(0x30 + code - zero).unwrap())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_partial_dates_and_local_digits() {
        let partial = DAY_MONTH_YEAR.apply("２９٠٢2");
        assert_eq!(partial.text, "29.02.2");
        assert!(!partial.complete);
        assert_eq!(ISO_DATE.apply("20261129").text, "2026-11-29");
        assert_eq!(Pattern::new("AA-00").apply("Жя72").raw, "Жя72");
    }

    #[test]
    fn preserves_minutes_and_seconds_when_the_hours_have_one_digit() {
        let value = "0:06:20";
        assert_eq!(HOURS_MINUTES_SECONDS.apply(value).text, "00:06:20");
        let edit = HOURS_MINUTES_SECONDS.replace("10:15:30", 0..8, value);
        assert_eq!(edit.text, "00:06:20");
        assert_eq!(edit.caret, 8);
        assert_eq!(HOURS_MINUTES.apply("7:03").text, "07:03");
        assert_eq!(HOURS_MINUTES_SECONDS.apply("070320").text, "07:03:20");
    }

    #[test]
    fn selection_and_separator_deletion_keep_the_caret() {
        assert_eq!(HOURS_MINUTES.replace("07:15", 3..5, "5").text, "07:5");
        let backspace = HOURS_MINUTES.erase("07:15", 3, true);
        assert_eq!((backspace.text.as_str(), backspace.caret), ("01:5", 1));
        assert_eq!(HOURS_MINUTES.erase("07:15", 2, false).text, "07:5");
    }

    #[test]
    fn editable_values_can_match_the_prefix_literal() {
        let pattern = Pattern::new("1-00");
        assert_eq!(pattern.format_raw("12").text, "1-12");
        assert_eq!(pattern.apply("1-12").raw, "12");
        assert_eq!(pattern.replace("", 0..0, "1").text, "1-1");
        assert_eq!(pattern.replace("", 0..0, "1-12").text, "1-12");
    }
}
