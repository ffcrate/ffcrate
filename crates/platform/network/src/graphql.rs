//! Bounded JSON examination for the native GraphQL health probe.
#[derive(PartialEq, Eq)]
enum Kind {
    String,
    EmptyArray,
    Other,
}

struct Response<'a> {
    rest: &'a str,
    typename: bool,
    errors: bool,
    seen_data: bool,
}

impl<'a> Response<'a> {
    fn trim(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\n', '\r', '\t']);
    }
    fn read(&mut self, token: char) -> bool {
        self.trim();
        if let Some(after) = self.rest.strip_prefix(token) {
            self.rest = after;
            true
        } else {
            false
        }
    }

    fn text(&mut self) -> Option<String> {
        if !self.read('"') {
            return None;
        }
        let mut output = String::new();
        while let Some(ch) = self.rest.chars().next() {
            self.rest = &self.rest[ch.len_utf8()..];
            match ch {
                '"' => return Some(output),
                '\\' => {
                    let ch = self.rest.chars().next()?;
                    self.rest = &self.rest[ch.len_utf8()..];
                    output.push(match ch {
                        '"' | '\\' | '/' => ch,
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        'b' => '\u{8}',
                        'f' => '\u{c}',
                        'u' => {
                            let high = self.hex()?;
                            if (0xd800..=0xdbff).contains(&high) {
                                self.rest = self.rest.strip_prefix("\\u")?;
                                let low = self.hex()?;
                                if !(0xdc00..=0xdfff).contains(&low) {
                                    return None;
                                }
                                char::from_u32(0x10000 + ((high - 0xd800) << 10) + low - 0xdc00)?
                            } else {
                                char::from_u32(high)?
                            }
                        }
                        _ => return None,
                    });
                }
                '\0'..='\u{1f}' => return None,
                _ => output.push(ch),
            }
        }
        None
    }

    fn hex(&mut self) -> Option<u32> {
        let value = self.rest.get(..4)?;
        if !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        self.rest = &self.rest[4..];
        u32::from_str_radix(value, 16).ok()
    }

    fn value(&mut self, depth: u8, scope: u8) -> Option<Kind> {
        self.trim();
        if depth >= 32 {
            return None;
        }
        match self.rest.chars().next()? {
            '{' => {
                self.rest = &self.rest[1..];
                if !self.read('}') {
                    loop {
                        let key = self.text()?;
                        if !self.read(':') {
                            return None;
                        }
                        if scope == 1 && key == "data" {
                            if self.seen_data {
                                return None;
                            }
                            self.seen_data = true;
                        }
                        let child =
                            self.value(depth + 1, if scope == 1 && key == "data" { 2 } else { 0 })?;
                        if scope == 1 && key == "errors" {
                            self.errors |= child != Kind::EmptyArray;
                        }
                        if scope == 2 && key == "__typename" {
                            self.typename = child == Kind::String;
                        }
                        if self.read('}') {
                            break;
                        }
                        if !self.read(',') {
                            return None;
                        }
                    }
                }
                Some(Kind::Other)
            }
            '[' => {
                self.rest = &self.rest[1..];
                if self.read(']') {
                    return Some(Kind::EmptyArray);
                }
                loop {
                    self.value(depth + 1, 0)?;
                    if self.read(']') {
                        return Some(Kind::Other);
                    }
                    if !self.read(',') {
                        return None;
                    }
                }
            }
            '"' => {
                self.text()?;
                Some(Kind::String)
            }
            _ => {
                let end = self
                    .rest
                    .find([',', '}', ']', ' ', '\r', '\n', '\t'])
                    .unwrap_or(self.rest.len());
                let atom = &self.rest[..end];
                if !matches!(atom, "true" | "false" | "null")
                    && (!atom.bytes().all(|byte| b"-+.eE0123456789".contains(&byte))
                        || atom.parse::<f64>().is_err())
                {
                    return None;
                }
                self.rest = &self.rest[end..];
                Some(Kind::Other)
            }
        }
    }
}

pub fn graphql_ready(body: &[u8]) -> bool {
    if body.len() > 16384 {
        return false;
    }
    let Ok(rest) = std::str::from_utf8(body) else {
        return false;
    };
    let mut response = Response {
        rest,
        typename: false,
        errors: false,
        seen_data: false,
    };
    response.trim();
    if !response.rest.starts_with('{') || response.value(0, 1).is_none() {
        return false;
    }
    response.trim();
    response.rest.is_empty() && response.typename && !response.errors
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requires_top_level_data_and_no_errors() {
        assert!(graphql_ready(br#"{"data":{"__typename":"Query"}}"#));
        assert!(!graphql_ready(
            br#"{"data":{"__typename":"Query"},"errors":[{"message":"no"}]}"#
        ));
        assert!(!graphql_ready(br#"{"extensions":{"__typename":"Query"}}"#));
    }
}
