use alloc::{string::String, vec::Vec};

use super::Error;

#[derive(Clone, Debug)]
pub(super) enum Json {
    Empty,
    Bool(bool),
    Number(f64),
    Text(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn field(&self, name: &str) -> &Self {
        if let Self::Object(values) = self {
            if let Some((_, value)) = values.iter().find(|(key, _)| key == name) {
                return value;
            }
        }
        &Self::Empty
    }

    pub fn array(&self) -> &[Self] {
        if let Self::Array(values) = self {
            values
        } else {
            &[]
        }
    }

    pub fn number(&self) -> Option<f64> {
        if let Self::Number(value) = self {
            Some(*value)
        } else {
            None
        }
    }

    pub fn text(&self) -> Option<&str> {
        if let Self::Text(value) = self {
            Some(value)
        } else {
            None
        }
    }

    pub fn truth(&self) -> bool {
        matches!(self, Self::Bool(true)) || self.number() == Some(1.0)
    }
}

pub(super) fn parse(text: &str) -> Result<Json, Error> {
    let mut parser = Parser(text);
    let value = parser.value(0)?;
    if !parser.0.trim().is_empty() {
        return Err(Error::Format);
    }
    Ok(value)
}

struct Parser<'a>(&'a str);

impl Parser<'_> {
    fn next(&mut self, value: &str) -> bool {
        self.0 = self.0.trim_start_matches([' ', '\n', '\r', '\t']);
        if let Some(rest) = self.0.strip_prefix(value) {
            self.0 = rest;
            true
        } else {
            false
        }
    }

    fn value(&mut self, depth: u8) -> Result<Json, Error> {
        if depth >= 64 {
            return Err(Error::Limit);
        }
        if self.next("{") {
            return self
                .list("}", |p| {
                    if !p.next("\"") {
                        return Err(Error::Format);
                    }
                    let key = p.string()?;
                    if !p.next(":") {
                        return Err(Error::Format);
                    }
                    Ok((key, p.value(depth + 1)?))
                })
                .map(Json::Object);
        }
        if self.next("[") {
            return self.list("]", |p| p.value(depth + 1)).map(Json::Array);
        }
        if self.next("\"") {
            return self.string().map(Json::Text);
        }
        for (word, value) in [
            ("null", Json::Empty),
            ("true", Json::Bool(true)),
            ("false", Json::Bool(false)),
        ] {
            if self.next(word) {
                return Ok(value);
            }
        }
        self.number().map(Json::Number)
    }

    fn list<T>(
        &mut self,
        end: &str,
        mut item: impl FnMut(&mut Self) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        let mut values = Vec::new();
        if self.next(end) {
            return Ok(values);
        }
        loop {
            values.push(item(self)?);
            if self.next(end) {
                return Ok(values);
            }
            if !self.next(",") {
                return Err(Error::Format);
            }
        }
    }

    fn digit_count(&self) -> usize {
        self.0.bytes().take_while(u8::is_ascii_digit).count()
    }

    fn number(&mut self) -> Result<f64, Error> {
        let start = self.0;
        if let Some(rest) = self.0.strip_prefix('-') {
            self.0 = rest;
        }
        if let Some(rest) = self.0.strip_prefix('0') {
            self.0 = rest;
        } else {
            let count = self.digit_count();
            if count == 0 {
                return Err(Error::Format);
            }
            self.0 = &self.0[count..];
        }
        if let Some(rest) = self.0.strip_prefix('.') {
            self.0 = rest;
            let count = self.digit_count();
            if count == 0 {
                return Err(Error::Format);
            }
            self.0 = &self.0[count..];
        }
        if let Some(rest) = self.0.strip_prefix(['e', 'E']) {
            self.0 = rest.strip_prefix(['+', '-']).unwrap_or(rest);
            let count = self.digit_count();
            if count == 0 {
                return Err(Error::Format);
            }
            self.0 = &self.0[count..];
        }
        start[..start.len() - self.0.len()]
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or(Error::Format)
    }

    fn string(&mut self) -> Result<String, Error> {
        let mut result = String::new();
        loop {
            let character = self.character()?;
            match character {
                '"' => return Ok(result),
                '\\' => match self.character()? {
                    value @ ('"' | '\\' | '/') => result.push(value),
                    'b' => result.push('\u{8}'),
                    'f' => result.push('\u{c}'),
                    'n' => result.push('\n'),
                    'r' => result.push('\r'),
                    't' => result.push('\t'),
                    'u' => {
                        let first = self.unit()?;
                        let point = if (0xd800..=0xdbff).contains(&first) {
                            self.0 = self.0.strip_prefix("\\u").ok_or(Error::Format)?;
                            let second = self.unit()?;
                            if !(0xdc00..=0xdfff).contains(&second) {
                                return Err(Error::Format);
                            }
                            0x10000 + ((first - 0xd800) << 10) + second - 0xdc00
                        } else {
                            first
                        };
                        result.push(char::from_u32(point).ok_or(Error::Format)?);
                    }
                    _ => return Err(Error::Format),
                },
                value if value < ' ' => return Err(Error::Format),
                _ => result.push(character),
            }
        }
    }

    fn unit(&mut self) -> Result<u32, Error> {
        let digits = self.0.get(..4).ok_or(Error::Format)?;
        if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(Error::Format);
        }
        self.0 = &self.0[4..];
        u32::from_str_radix(digits, 16).map_err(|_| Error::Format)
    }

    fn character(&mut self) -> Result<char, Error> {
        let value = self.0.chars().next().ok_or(Error::Format)?;
        self.0 = &self.0[value.len_utf8()..];
        Ok(value)
    }
}
