use alloc::{
    collections::BTreeMap,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use core::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HtmlNode {
    Element(Element),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    pub tag: String,
    pub attributes: BTreeMap<String, String>,
    pub children: Vec<HtmlNode>,
}

impl Element {
    pub fn new(tag: impl Into<String>) -> Self {
        Self {
            tag: tag.into(),
            attributes: BTreeMap::new(),
            children: Vec::new(),
        }
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }

    pub fn has_class(&self, name: &str) -> bool {
        self.attribute("class")
            .is_some_and(|classes| classes.split_ascii_whitespace().any(|class| class == name))
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|child| match child {
            HtmlNode::Element(element) => Some(element),
            HtmlNode::Text(_) => None,
        })
    }

    pub fn text(&self) -> String {
        let mut text = String::new();
        self.collect_text(&mut text);
        text
    }

    fn collect_text(&self, out: &mut String) {
        for child in &self.children {
            match child {
                HtmlNode::Text(text) => out.push_str(text),
                HtmlNode::Element(element) => element.collect_text(out),
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    Size,
    Depth,
    Nodes,
}

impl fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Size => "HTML exceeds the input limit.",
            Self::Depth => "HTML exceeds the nesting limit.",
            Self::Nodes => "HTML exceeds the node limit.",
        })
    }
}

impl core::error::Error for ParseError {}

/// An inert, reusable HTML tree. It contains no executable script nodes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    pub root: Element,
    pub stylesheets: Vec<String>,
}

impl Document {
    pub fn parse(source: &str) -> Result<Self, ParseError> {
        if source.len() > 2 * 1024 * 1024 {
            return Err(ParseError::Size);
        }
        let mut parsing = Parser {
            source,
            stack: vec![Element::new("#document")],
            stylesheets: Vec::new(),
            count: 0,
        };
        parsing.parse()?;
        Ok(Self {
            root: parsing.stack.pop().unwrap(),
            stylesheets: parsing.stylesheets,
        })
    }
}

struct Parser<'a> {
    source: &'a str,
    stack: Vec<Element>,
    stylesheets: Vec<String>,
    count: usize,
}

impl Parser<'_> {
    fn append(&mut self, node: HtmlNode) {
        let children = &mut self.stack.last_mut().unwrap().children;
        if let HtmlNode::Text(text) = &node
            && let Some(HtmlNode::Text(last)) = children.last_mut()
        {
            last.push_str(text);
        } else {
            children.push(node);
        }
    }

    fn end(&mut self, index: usize) {
        while self.stack.len() > index {
            let element = self.stack.pop().unwrap();
            self.append(HtmlNode::Element(element));
        }
    }

    fn implied(&mut self, tag: &str) {
        let sibling = match tag {
            "li" => Some((&["li"][..], &["ul", "ol", "menu"][..])),
            "dt" | "dd" => Some((&["dt", "dd"][..], &["dl"][..])),
            "td" | "th" => Some((&["td", "th"][..], &["tr", "table"][..])),
            "tr" => Some((&["tr"][..], &["thead", "tbody", "tfoot", "table"][..])),
            "thead" | "tbody" | "tfoot" => Some((&["thead", "tbody", "tfoot"][..], &["table"][..])),
            "option" => Some((&["option"][..], &["select", "datalist"][..])),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                Some((&["h1", "h2", "h3", "h4", "h5", "h6"][..], &[][..]))
            }
            "a" => Some((&["a"][..], &[][..])),
            _ => None,
        };
        if block(tag)
            && let Some(index) = self.stack.iter().rposition(|element| element.tag == "p")
        {
            self.end(index);
        }
        if let Some((tags, boundaries)) = sibling
            && let Some((index, element)) =
                self.stack.iter().enumerate().rev().find(|(_, element)| {
                    tags.contains(&element.tag.as_str())
                        || boundaries.contains(&element.tag.as_str())
                })
            && tags.contains(&element.tag.as_str())
        {
            self.end(index);
        }
    }

    fn parse(&mut self) -> Result<(), ParseError> {
        while !self.source.is_empty() {
            self.count += 1;
            if self.count > 30_000 {
                return Err(ParseError::Nodes);
            }
            let source = self.source;
            if let Some(comment) = source.strip_prefix("<!--") {
                self.source = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            } else if source.starts_with("<!") || source.starts_with("<?") {
                self.source = source.find('>').map_or("", |end| &source[end + 1..]);
            } else if let Some((size, item)) = tag(source) {
                self.source = &source[size..];
                match item {
                    Tag::Close(tag) => {
                        if let Some(index) =
                            self.stack.iter().rposition(|element| element.tag == tag)
                        {
                            self.end(index);
                        }
                    }
                    Tag::Open(mut element, closed) => {
                        self.implied(&element.tag);
                        match element.tag.as_str() {
                            "script" | "style" | "template" | "title" | "textarea" => {
                                if closed {
                                    if element.tag == "textarea" {
                                        self.append(HtmlNode::Element(element));
                                    }
                                    continue;
                                }
                                let (raw, rest) = raw_text(self.source, &element.tag);
                                self.source = rest;
                                match element.tag.as_str() {
                                    "style" => self.stylesheets.push(raw.to_string()),
                                    "textarea" => {
                                        element.children.push(HtmlNode::Text(decode(raw, false)));
                                        self.append(HtmlNode::Element(element));
                                    }
                                    _ => {}
                                }
                            }
                            tag if closed || void(tag) => self.append(HtmlNode::Element(element)),
                            _ => {
                                if self.stack.len() >= 96 {
                                    return Err(ParseError::Depth);
                                }
                                self.stack.push(element);
                            }
                        }
                    }
                }
            } else {
                let next = source[usize::from(source.starts_with('<'))..].find('<');
                let end = next.map_or(source.len(), |at| at + usize::from(source.starts_with('<')));
                self.append(HtmlNode::Text(decode(&source[..end], false)));
                self.source = &source[end..];
            }
        }
        self.end(1);
        Ok(())
    }
}

fn raw_text<'a>(source: &'a str, name: &str) -> (&'a str, &'a str) {
    for (at, _) in source.match_indices("</") {
        let tail = &source[at + 2..];
        if tail
            .get(..name.len())
            .is_some_and(|tag| tag.eq_ignore_ascii_case(name))
            && tail
                .as_bytes()
                .get(name.len())
                .is_some_and(|c| *c == b'>' || *c == b'/' || c.is_ascii_whitespace())
            && let Some(close) = tail.find('>')
        {
            return (&source[..at], &tail[close + 1..]);
        }
    }
    (source, "")
}

enum Tag {
    Open(Element, bool),
    Close(String),
}

fn tag(source: &str) -> Option<(usize, Tag)> {
    let tail = source.strip_prefix('<')?;
    let closing = tail.starts_with('/');
    let tail = if closing { &tail[1..] } else { tail };
    if !tail.as_bytes().first()?.is_ascii_alphabetic() {
        return None;
    }
    let mut index = tail
        .find(|c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>'))
        .unwrap_or(tail.len());
    let name = tail[..index].to_ascii_lowercase();
    let prefix = 1 + usize::from(closing);
    if closing {
        return Some((prefix + tail.find('>')? + 1, Tag::Close(name)));
    }
    let mut element = Element::new(name);
    let bytes = tail.as_bytes();
    loop {
        while bytes.get(index)?.is_ascii_whitespace() {
            index += 1;
        }
        match bytes.get(index)? {
            b'>' => return Some((prefix + index + 1, Tag::Open(element, false))),
            b'/' if bytes.get(index + 1) == Some(&b'>') => {
                return Some((prefix + index + 2, Tag::Open(element, true)));
            }
            b'/' | b'=' => {
                index += 1;
                continue;
            }
            b'<' => return None,
            _ => {}
        }
        let start = index;
        while bytes
            .get(index)
            .is_some_and(|c| !c.is_ascii_whitespace() && !matches!(c, b'=' | b'/' | b'>'))
        {
            index += 1;
        }
        let key = tail[start..index].to_ascii_lowercase();
        while bytes.get(index)?.is_ascii_whitespace() {
            index += 1;
        }
        let value = if bytes.get(index) == Some(&b'=') {
            index += 1;
            while bytes.get(index)?.is_ascii_whitespace() {
                index += 1;
            }
            if matches!(bytes.get(index), Some(b'\'' | b'"')) {
                let quote = bytes[index] as char;
                index += 1;
                let end = index + tail[index..].find(quote)?;
                let value = decode(&tail[index..end], true);
                index = end + 1;
                value
            } else {
                let start = index;
                while bytes
                    .get(index)
                    .is_some_and(|c| !c.is_ascii_whitespace() && *c != b'>')
                {
                    index += 1;
                }
                decode(&tail[start..index], true)
            }
        } else {
            String::new()
        };
        if !key.starts_with("on") && element.attributes.len() < 128 {
            element.attributes.entry(key).or_insert(value);
        }
    }
}

pub(crate) fn block(tag: &str) -> bool {
    matches!(
        tag,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "body"
            | "caption"
            | "center"
            | "details"
            | "dialog"
            | "div"
            | "dl"
            | "dt"
            | "dd"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "header"
            | "hgroup"
            | "hr"
            | "html"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "li"
            | "main"
            | "menu"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "summary"
            | "table"
            | "tbody"
            | "td"
            | "tfoot"
            | "th"
            | "thead"
            | "tr"
            | "ul"
            | "video"
            | "audio"
            | "iframe"
            | "file"
    )
}

fn void(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

pub(crate) fn decode(mut source: &str, attribute: bool) -> String {
    let mut value = String::new();
    while let Some(at) = source.find('&') {
        value.push_str(&source[..at]);
        source = &source[at + 1..];
        if let Some((length, ch)) = numeric(source) {
            value.push(ch);
            source = &source[length..];
        } else if let Some((length, named)) = crate::entities::named(source, attribute) {
            value.push_str(named);
            source = &source[length..];
        } else {
            value.push('&');
        }
    }
    value.push_str(source);
    if value.contains('\0') {
        value.replace('\0', "\u{fffd}")
    } else {
        value
    }
}

fn numeric(source: &str) -> Option<(usize, char)> {
    let raw = source.strip_prefix('#')?;
    let (raw, base, prefix) = if let Some(hex) = raw.strip_prefix(['x', 'X']) {
        (hex, 16, 2)
    } else {
        (raw, 10, 1)
    };
    let length = raw
        .bytes()
        .take_while(|b| {
            if base == 16 {
                b.is_ascii_hexdigit()
            } else {
                b.is_ascii_digit()
            }
        })
        .count();
    if length == 0 {
        return None;
    }
    let value = u32::from_str_radix(&raw[..length], base).unwrap_or(0);
    const WINDOWS: [u16; 32] = [
        8364, 129, 8218, 402, 8222, 8230, 8224, 8225, 710, 8240, 352, 8249, 338, 141, 381, 143,
        144, 8216, 8217, 8220, 8221, 8226, 8211, 8212, 732, 8482, 353, 8250, 339, 157, 382, 376,
    ];
    let value = if (0x80..0xa0).contains(&value) {
        u32::from(WINDOWS[(value - 0x80) as usize])
    } else {
        value
    };
    Some((
        prefix + length + usize::from(raw.as_bytes().get(length) == Some(&b';')),
        char::from_u32(value)
            .filter(|ch| *ch != '\0')
            .unwrap_or('\u{fffd}'),
    ))
}
