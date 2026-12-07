use alloc::{collections::BTreeSet, string::String};

use crate::{Inline, InlineImage, RichDocument, Size, TextBlock, TextStyle};

impl RichDocument {
    /// Import the Markdown elements supported by the rich editor. Image references are
    /// preserved as placeholders until the application chooses how to resolve them.
    pub fn from_markdown(source: &str) -> Self {
        Self::from_markdown_with_images(source, |_| None)
    }

    /// Resolve an image destination to a trusted renderer asset, without changing the
    /// original destination used on export. The parser never opens a file or a URL.
    pub fn from_markdown_with_images(
        source: &str,
        mut resolve: impl FnMut(&str) -> Option<String>,
    ) -> Self {
        let mut reader = Reader {
            document: Self::new(),
            resolve: &mut resolve,
        };
        let mut lines = source.split_inclusive('\n');
        while let Some(line) = lines.next() {
            let (text, newline) = split_line(line);
            if let Some((mark, width, info)) = fence(text)
                && (mark != '`' || !info.contains('`'))
            {
                let mut code = String::new();
                for line in lines.by_ref() {
                    let (text, newline) = split_line(line);
                    if fence(text).is_some_and(|(end, count, tail)| {
                        mark == end && count >= width && tail.trim().is_empty()
                    }) {
                        break;
                    }
                    code.push_str(text);
                    code.push_str(newline);
                }
                reader.span(
                    &code,
                    TextStyle {
                        block: TextBlock::Code,
                        ..Default::default()
                    },
                    None,
                );
                continue;
            }
            let (prefix, content, block) = paragraph(text);
            if !prefix.is_empty() {
                reader.span(
                    prefix,
                    TextStyle {
                        block,
                        ..Default::default()
                    },
                    None,
                );
            }
            let style = match block {
                TextBlock::Heading(_) => TextStyle {
                    block,
                    ..Default::default()
                },
                _ => TextStyle::default(),
            };
            reader.inline(content, style, None, 0);
            reader.span(newline, TextStyle::default(), None);
        }
        reader.document
    }

    /// Write portable Markdown. Custom colors, highlights, sizes, and image geometry
    /// are visual editor settings. Inline widgets export their accessible label.
    pub fn to_markdown(&self) -> String {
        let mut out = Writer {
            value: String::new(),
            line_start: true,
        };
        let mut items = self.items().iter().peekable();
        while let Some(item) = items.next() {
            match item {
                Inline::Text { text, style } if style.block == TextBlock::Code => {
                    let mut code = String::from(text);
                    while let Some(Inline::Text { text, style }) = items.peek() {
                        if style.block != TextBlock::Code {
                            break;
                        }
                        code.push_str(text);
                        items.next();
                    }
                    out.fenced_code(&code);
                }
                Inline::Text { text, style } => {
                    let style = portable_style(*style);
                    let mut joined = None;
                    while let Some(Inline::Text {
                        text: next,
                        style: next_style,
                    }) = items.peek()
                    {
                        if portable_style(*next_style) != style {
                            break;
                        }
                        joined
                            .get_or_insert_with(|| String::from(text))
                            .push_str(next);
                        items.next();
                    }
                    out.span(joined.as_deref().unwrap_or(text), style);
                }
                Inline::Link {
                    text,
                    destination,
                    style,
                } => {
                    out.start(style.block);
                    out.value.push('[');
                    styled(&mut out.value, &text.replace('\n', " "), *style, false);
                    while let Some(Inline::Link {
                        text,
                        destination: next,
                        style,
                    }) = items.peek()
                    {
                        if next != destination {
                            break;
                        }
                        styled(&mut out.value, &text.replace('\n', " "), *style, false);
                        items.next();
                    }
                    out.value.push(']');
                    write_destination(&mut out.value, destination);
                }
                Inline::Image(image) => {
                    out.start(TextBlock::Plain);
                    out.value.push_str("![");
                    escape(&mut out.value, &image.alt.replace('\n', " "), false);
                    out.value.push(']');
                    write_destination(
                        &mut out.value,
                        image.markdown_source.as_deref().unwrap_or(&image.source),
                    );
                }
                Inline::Widget { label, .. } => out.span(label, TextStyle::default()),
            }
        }
        out.value
    }
}

fn split_line(text: &str) -> (&str, &str) {
    text.strip_suffix('\n')
        .map_or((text.trim_end_matches('\r'), ""), |line| {
            (line.trim_end_matches('\r'), "\n")
        })
}

fn unindent(text: &str) -> &str {
    let trimmed = text.trim_start_matches(' ');
    if text.len() - trimmed.len() <= 3 {
        trimmed
    } else {
        text
    }
}

fn fence(text: &str) -> Option<(char, usize, &str)> {
    let text = unindent(text);
    let marker = text.chars().next().filter(|ch| matches!(ch, '`' | '~'))?;
    let width = run(text.as_bytes(), marker as u8);
    (width >= 3).then(|| (marker, width, &text[width..]))
}

fn paragraph(text: &str) -> (&str, &str, TextBlock) {
    let line = unindent(text);
    let hashes = run(line.as_bytes(), b'#');
    if (1..=6).contains(&hashes) && line[hashes..].starts_with([' ', '\t']) {
        let heading = line[hashes..].trim();
        let before_end = heading.trim_end_matches('#');
        let heading = if before_end.ends_with([' ', '\t']) {
            before_end.trim_end()
        } else {
            heading
        };
        return ("", heading, TextBlock::Heading(hashes as u8));
    }
    if let Some(quote) = line.strip_prefix('>') {
        return (
            "> ",
            quote.strip_prefix(' ').unwrap_or(quote),
            TextBlock::Quote,
        );
    }
    if let Some(prefix) = list_prefix(line) {
        return (prefix, &line[prefix.len()..], TextBlock::ListItem);
    }
    ("", text, TextBlock::Plain)
}

fn list_prefix(line: &str) -> Option<&str> {
    let bytes = line.as_bytes();
    match bytes {
        [b'-' | b'+' | b'*', b' ', ..] => Some(&line[..2]),
        _ => {
            let digits = bytes
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            if (1..=9).contains(&digits)
                && matches!(bytes.get(digits..), Some([b'.' | b')', b' ', ..]))
            {
                Some(&line[..digits + 2])
            } else {
                None
            }
        }
    }
}

struct Reader<'a> {
    document: RichDocument,
    resolve: &'a mut dyn FnMut(&str) -> Option<String>,
}

impl Reader<'_> {
    fn span(&mut self, text: &str, style: TextStyle, link: Option<&str>) {
        if text.is_empty() {
            return;
        }
        self.document.push(if let Some(destination) = link {
            Inline::Link {
                text: text.into(),
                destination: destination.into(),
                style,
            }
        } else {
            Inline::Text {
                text: text.into(),
                style,
            }
        });
    }

    fn inline(&mut self, text: &str, style: TextStyle, link: Option<&str>, depth: usize) {
        if depth == 16 {
            self.span(text, style, link);
            return;
        }
        let mut start = 0;
        let mut at = 0;
        let mut no_emphasis_end = [[false; 4]; 2];
        let mut no_label_end = false;
        let mut missing_code_runs = BTreeSet::new();
        let bytes = text.as_bytes();
        while at < bytes.len() {
            let marker = bytes[at];
            match marker {
                b'\\' if bytes.get(at + 1).is_some_and(u8::is_ascii_punctuation) => {
                    self.span(&text[start..at], style, link);
                    self.span(&text[at + 1..at + 2], style, link);
                    at += 2;
                }
                b'`' => {
                    let width = run(&bytes[at..], marker);
                    let body = at + width;
                    let end = if missing_code_runs.contains(&width) {
                        None
                    } else {
                        closing_code(&bytes[body..], width).map(|end| body + end)
                    };
                    let Some(end) = end else {
                        missing_code_runs.insert(width);
                        at = body;
                        continue;
                    };
                    self.span(&text[start..at], style, link);
                    let code = &text[body..end];
                    let code = if code.starts_with(' ')
                        && code.ends_with(' ')
                        && !code.trim_matches(' ').is_empty()
                    {
                        &code[1..code.len() - 1]
                    } else {
                        code
                    };
                    self.span(
                        code,
                        TextStyle {
                            code: true,
                            ..style
                        },
                        link,
                    );
                    at = end + width;
                }
                b'*' | b'_' => {
                    let width = run(&bytes[at..], marker);
                    let body = at + width;
                    let group = usize::from(marker == b'_');
                    if width > 3
                        || !text[body..]
                            .chars()
                            .next()
                            .is_some_and(|ch| !ch.is_whitespace())
                        || (marker == b'_'
                            && text[..at]
                                .chars()
                                .next_back()
                                .is_some_and(char::is_alphanumeric))
                        || no_emphasis_end[group][width]
                    {
                        at = body;
                        continue;
                    }
                    let Some(end) = closing_emphasis(&text[body..], marker, width) else {
                        no_emphasis_end[group][width] = true;
                        at = body;
                        continue;
                    };
                    self.span(&text[start..at], style, link);
                    let marked = TextStyle {
                        italic: style.italic || width != 2,
                        bold: if width >= 2 { Some(true) } else { style.bold },
                        ..style
                    };
                    self.inline(&text[body..body + end], marked, link, depth + 1);
                    at = body + end + width;
                }
                b'[' | b'!'
                    if link.is_none()
                        && !no_label_end
                        && (marker == b'[' || bytes.get(at + 1) == Some(&b'[')) =>
                {
                    let body = at + if marker == b'!' { 2 } else { 1 };
                    let (label, tail) = match label_end(&text[body..]) {
                        Some(end) => (&text[body..body + end], body + end + 1),
                        None => {
                            no_label_end = !bytes[body..].contains(&b']');
                            at = body;
                            continue;
                        }
                    };
                    let Some((destination, end)) = read_destination(&text[tail..]) else {
                        at += 1;
                        continue;
                    };
                    self.span(&text[start..at], style, link);
                    let destination = unescape(destination);
                    if marker == b'!' {
                        let asset = (self.resolve)(&destination).unwrap_or_default();
                        let mut image =
                            InlineImage::new(asset, Size::new(128.0, 72.0)).alt(unescape(label));
                        image.markdown_source = Some(destination);
                        self.document.push(Inline::Image(image));
                    } else {
                        self.inline(label, style, Some(&destination), depth + 1);
                    }
                    at = tail + end;
                }
                _ => {
                    at += 1;
                    continue;
                }
            }
            start = at;
        }
        self.span(&text[start..], style, link);
    }
}

fn run(bytes: &[u8], marker: u8) -> usize {
    bytes.iter().take_while(|byte| **byte == marker).count()
}

fn closing_code(bytes: &[u8], width: usize) -> Option<usize> {
    let mut at = 0;
    while let Some(offset) = bytes[at..].iter().position(|byte| *byte == b'`') {
        at += offset;
        let length = run(&bytes[at..], b'`');
        if length == width {
            return Some(at);
        }
        at += length;
    }
    None
}

fn closing_emphasis(text: &str, marker: u8, width: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let ch = bytes[at];
        if ch == b'\\' && bytes.get(at + 1).is_some_and(u8::is_ascii_punctuation) {
            at += 2;
            continue;
        }
        if ch == b'`' {
            let length = run(&bytes[at..], ch);
            at += length;
            if let Some(close) = closing_code(&bytes[at..], length) {
                at += close + length;
            }
            continue;
        }
        if ch == marker {
            let length = run(&bytes[at..], marker);
            let end = at + length;
            if at != 0
                && length >= width
                && length <= 3
                && !text[..at]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_whitespace)
                && !(marker == b'_'
                    && text[end..]
                        .chars()
                        .next()
                        .is_some_and(char::is_alphanumeric))
            {
                return Some(end - width);
            }
            at = end;
        } else {
            at += 1;
        }
    }
    None
}

fn label_end(text: &str) -> Option<usize> {
    let mut depth = 0;
    let mut escaped = false;
    for (at, ch) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '[' if depth == 32 => return None,
            '[' => depth += 1,
            ']' if depth == 0 => return Some(at),
            ']' => depth -= 1,
            _ => {}
        }
    }
    None
}

fn read_destination(text: &str) -> Option<(&str, usize)> {
    let rest = text.strip_prefix('(')?;
    let mut escaped = false;
    let mut depth = 0;
    if let Some(angle) = rest.strip_prefix('<') {
        for (at, ch) in angle.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            match ch {
                '\\' => escaped = true,
                '>' => {
                    return angle[at + 1..]
                        .starts_with(')')
                        .then_some((&angle[..at], at + 4));
                }
                _ => {}
            }
        }
        return None;
    }
    for (at, ch) in rest.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '(' => depth += 1,
            ')' if depth == 0 => return Some((&rest[..at], at + 2)),
            ')' => depth -= 1,
            ch if ch.is_whitespace() => return None,
            _ => {}
        }
    }
    None
}

fn unescape(text: &str) -> String {
    let mut result = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek().is_some_and(char::is_ascii_punctuation) {
            result.push(chars.next().unwrap());
        } else {
            result.push(ch);
        }
    }
    result
}

struct Writer {
    value: String,
    line_start: bool,
}

impl Writer {
    fn start(&mut self, block: TextBlock) {
        if self.line_start
            && let TextBlock::Heading(level) = block
        {
            self.value
                .extend(core::iter::repeat_n('#', usize::from(level.clamp(1, 6))));
            self.value.push(' ');
        }
        self.line_start = false;
    }

    fn span(&mut self, text: &str, style: TextStyle) {
        for line in text.split_inclusive('\n') {
            let (mut text, newline) = split_line(line);
            if !text.is_empty() {
                let line_start = self.line_start;
                self.start(style.block);
                let marker = if line_start {
                    match style.block {
                        TextBlock::Quote if text.starts_with("> ") => Some("> "),
                        TextBlock::ListItem => list_prefix(text),
                        _ => None,
                    }
                } else {
                    None
                };
                if let Some(prefix) = marker {
                    self.value.push_str(prefix);
                    text = &text[prefix.len()..];
                }
                styled(&mut self.value, text, style, line_start && marker.is_none());
            }
            if !newline.is_empty() {
                self.value.push('\n');
                self.line_start = true;
            }
        }
    }

    fn fenced_code(&mut self, code: &str) {
        if !self.line_start {
            self.value.push('\n');
        }
        let fence = backticks(code, 3);
        self.value.push_str(&fence);
        self.value.push('\n');
        self.value.push_str(code);
        if !code.ends_with('\n') {
            self.value.push('\n');
        }
        self.value.push_str(&fence);
        self.value.push('\n');
        self.line_start = true;
    }
}

fn backticks(text: &str, minimum: usize) -> String {
    let mut width = 0;
    let mut longest = 0;
    for byte in text.bytes() {
        if byte == b'`' {
            width += 1;
            longest = longest.max(width);
        } else {
            width = 0;
        }
    }
    core::iter::repeat_n('`', minimum.max(longest + 1)).collect()
}

fn portable_style(style: TextStyle) -> TextStyle {
    TextStyle {
        bold: style.bold.filter(|bold| *bold),
        italic: style.italic,
        code: style.code,
        block: style.block,
        ..Default::default()
    }
}

fn styled(out: &mut String, text: &str, style: TextStyle, line_start: bool) {
    let bold = style.bold == Some(true);
    if text.is_empty() || (!style.code && !style.italic && !bold) {
        escape(out, text, line_start);
        return;
    }
    let inner = if style.code { text } else { text.trim() };
    if inner.is_empty() {
        escape(out, text, line_start);
        return;
    }
    let first = if style.code {
        0
    } else {
        text.len() - text.trim_start().len()
    };
    out.push_str(&text[..first]);
    let marks = usize::from(bold) * 2 + usize::from(style.italic);
    let delimiter = if out.ends_with('*') { '_' } else { '*' };
    out.extend(core::iter::repeat_n(delimiter, marks));
    if style.code {
        let ticks = backticks(inner, 1);
        let pad = inner.starts_with('`')
            || inner.ends_with('`')
            || (inner.starts_with(' ')
                && inner.ends_with(' ')
                && !inner.trim_matches(' ').is_empty());
        out.push_str(&ticks);
        if pad {
            out.push(' ');
        }
        out.push_str(inner);
        if pad {
            out.push(' ');
        }
        out.push_str(&ticks);
    } else {
        escape(out, inner, false);
    }
    out.extend(core::iter::repeat_n(delimiter, marks));
    out.push_str(&text[first + inner.len()..]);
}

fn escape(out: &mut String, text: &str, line_start: bool) {
    let trimmed = unindent(text);
    let list = line_start.then(|| list_prefix(trimmed)).flatten();
    let marker = list.map(|prefix| text.len() - trimmed.len() + prefix.len() - 2);
    for (at, ch) in text.char_indices() {
        if matches!(
            ch,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '~' | '&'
        ) || (line_start && ch == '#')
            || marker == Some(at)
        {
            out.push('\\');
        }
        out.push(ch);
    }
}

fn write_destination(out: &mut String, destination: &str) {
    out.push_str("(<");
    for ch in destination.chars() {
        if matches!(ch, '\\' | '<' | '>') {
            out.push('\\');
        }
        match ch {
            '\r' => out.push_str("%0D"),
            '\n' => out.push_str("%0A"),
            _ => out.push(ch),
        }
    }
    out.push_str(">)");
}
