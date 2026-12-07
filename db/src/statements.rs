use super::Error;

#[derive(Clone, Copy)]
enum Statement {
    Empty,
    Explain,
    Create,
    CreateTemp,
    Regular,
    Trigger,
    TriggerBoundary,
    TriggerEnd,
}

impl Statement {
    fn token(self, word: &[u8]) -> Self {
        let is = |keyword: &[u8]| word.eq_ignore_ascii_case(keyword);
        match self {
            Self::Empty if is(b"EXPLAIN") => Self::Explain,
            Self::Empty | Self::Explain if is(b"CREATE") => Self::Create,
            Self::Create if is(b"TEMP") || is(b"TEMPORARY") => Self::CreateTemp,
            Self::Create | Self::CreateTemp if is(b"TRIGGER") => Self::Trigger,
            Self::TriggerBoundary if is(b"END") => Self::TriggerEnd,
            Self::Trigger | Self::TriggerBoundary | Self::TriggerEnd => Self::Trigger,
            _ => Self::Regular,
        }
    }

    fn needs_trigger_end(self) -> bool {
        matches!(self, Self::Trigger | Self::TriggerBoundary)
    }
}

fn identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$' | 128..=255)
}

fn quoted_end(bytes: &[u8], mut cursor: usize, quote: u8) -> Result<usize, Error> {
    let end = if quote == b'[' { b']' } else { quote };
    loop {
        let offset = bytes[cursor..]
            .iter()
            .position(|&byte| byte == end)
            .ok_or_else(|| Error::input("unterminated SQL quote"))?;
        cursor += offset + 1;
        if quote == b'[' || bytes.get(cursor) != Some(&end) {
            return Ok(cursor);
        }
        cursor += 1;
    }
}

/// Android executes one statement per call. A trigger ends at the standalone
/// END after a step's semicolon, per SQLite's statement-completeness rules.
pub(super) fn split(source: &str) -> Result<Vec<&str>, Error> {
    if source.contains('\0') {
        return Err(Error::input("SQL contains NUL"));
    }
    let bytes = source.as_bytes();
    let mut result = Vec::new();
    let mut state = Statement::Empty;
    let (mut cursor, mut start) = (0, 0);
    while let Some(&byte) = bytes.get(cursor) {
        let offset = cursor;
        cursor += 1;
        match byte {
            b'-' if bytes.get(cursor) == Some(&b'-') => {
                cursor = bytes[cursor..]
                    .iter()
                    .position(|&byte| byte == b'\n')
                    .map_or(bytes.len(), |offset| cursor + offset);
            }
            b'/' if bytes.get(cursor) == Some(&b'*') => {
                cursor = bytes[cursor + 1..]
                    .windows(2)
                    .position(|pair| pair == b"*/")
                    .map_or(bytes.len(), |offset| cursor + 3 + offset);
            }
            0xef if bytes[cursor..].starts_with(&[0xbb, 0xbf]) => cursor += 2,
            byte if byte.is_ascii_whitespace() => {}
            quote @ (b'\'' | b'"' | b'[' | 0x60) => {
                cursor = quoted_end(bytes, cursor, quote)?;
                state = state.token(&[]);
            }
            b';' if state.needs_trigger_end() => state = Statement::TriggerBoundary,
            b';' => {
                if !matches!(state, Statement::Empty) {
                    result.push(&source[start..offset]);
                }
                state = Statement::Empty;
                start = cursor;
            }
            byte if identifier_byte(byte) => {
                while bytes.get(cursor).is_some_and(|&byte| identifier_byte(byte)) {
                    cursor += 1;
                }
                state = state.token(&bytes[offset..cursor]);
            }
            _ => state = state.token(&[]),
        }
    }
    if state.needs_trigger_end() {
        return Err(Error::input("unterminated SQL trigger"));
    }
    if !matches!(state, Statement::Empty) {
        result.push(&source[start..]);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_keeps_trigger_steps_and_end_identifier() {
        let script = "CREATE TABLE source(end INTEGER);
            CREATE TABLE result(value INTEGER, label TEXT);
            CREATE TEMP TRIGGER copy_order AFTER INSERT ON source BEGIN
                INSERT INTO result VALUES (new.end, 'a;''b');
                UPDATE result SET value = CASE WHEN value > 0 THEN value + 1 ELSE 0 END;
            END /* close trigger */ ;
            INSERT INTO source VALUES (42)
            -- final statement has no semicolon";
        let parts = split(script).unwrap();
        assert_eq!(parts.len(), 4);
        #[cfg(any(target_os = "windows", target_os = "linux", target_vendor = "apple"))]
        {
            use crate::{Connection, Value};
            let mut connection = Connection::memory().unwrap();
            for sql in parts {
                connection.script(sql).unwrap();
            }
            let rows = connection
                .query("SELECT value, label FROM result", &[])
                .unwrap();
            assert_eq!(
                rows.rows,
                vec![vec![Value::Integer(43), Value::Text("a;'b".into())]]
            );
        }
    }
}
