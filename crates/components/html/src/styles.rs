use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use ffcrate::{
    Align, Color, Direction, Distribution, Edges, FlexWrap, TextAlign, TextScript, TextStyle,
    Theme, i18n::TextDirection,
};

use crate::Element;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Display {
    #[default]
    Inline,
    Block,
    InlineBlock,
    Flex,
    Grid,
    None,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum WhiteSpace {
    Normal,
    Preserve,
    PreWrap,
    PreLine,
    NoWrap,
}

#[derive(Clone)]
pub(crate) struct Style {
    pub display: Display,
    pub text: TextStyle,
    pub font: Option<String>,
    pub align: TextAlign,
    pub direction: Option<TextDirection>,
    pub space: WhiteSpace,
    pub width: Option<f32>,
    pub max_width: Option<f32>,
    pub height: Option<f32>,
    pub line_height: Option<f32>,
    pub padding: Edges,
    pub margin: Edges,
    pub background: Option<Color>,
    pub border: Option<Color>,
    pub radius: f32,
    pub flex_direction: Direction,
    pub wrap: FlexWrap,
    pub justify: Distribution,
    pub items: Align,
    pub gap: f32,
    pub list_marker: Option<String>,
    pub object_fit: ffcrate::ImageFit,
    pub scroll_x: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            display: Display::Inline,
            text: TextStyle::default(),
            font: None,
            align: TextAlign::Start,
            direction: None,
            space: WhiteSpace::Normal,
            width: None,
            max_width: None,
            height: None,
            line_height: None,
            padding: Edges::default(),
            margin: Edges::default(),
            background: None,
            border: None,
            radius: 0.0,
            flex_direction: Direction::Row,
            wrap: FlexWrap::NoWrap,
            justify: Distribution::Start,
            items: Align::Stretch,
            gap: 0.0,
            list_marker: None,
            object_fit: ffcrate::ImageFit::Contain,
            scroll_x: false,
        }
    }
}

impl Style {
    pub fn for_element(
        &self,
        element: &Element,
        width: f32,
        root_em: f32,
        theme: Theme,
        lesson: bool,
    ) -> Self {
        let tag = element.tag.as_str();
        let mut style = Self {
            display: if crate::dom::block(tag) {
                Display::Block
            } else {
                Display::Inline
            },
            text: self.text,
            font: self.font.clone(),
            align: self.align,
            direction: self.direction,
            space: self.space,
            line_height: self.line_height,
            list_marker: self.list_marker.clone(),
            ..Self::default()
        };
        let em = style.text.size.unwrap_or(root_em);
        // Block-level decorations do not become run highlights in following paragraphs.
        match tag {
            "head" | "noscript" | "meta" | "link" | "base" | "source" | "track" | "col"
            | "colgroup" | "object" | "embed" => style.display = Display::None,
            "b" | "strong" | "th" => style.text.bold = Some(true),
            "i" | "em" | "cite" | "dfn" | "var" => style.text.italic = true,
            "u" | "ins" | "a" => style.text.underline = true,
            "s" | "del" | "strike" => style.text.strike = true,
            "sub" => style.text.script = TextScript::Sub,
            "sup" => style.text.script = TextScript::Sup,
            "small" => style.text.size = Some(em * 0.82),
            "big" => style.text.size = Some(em * 1.2),
            "code" | "kbd" | "samp" | "tt" => style.text.code = true,
            "mark" => style.text.highlight = Some(Color::rgb(244, 211, 98)),
            "pre" => {
                style.text.code = true;
                style.space = WhiteSpace::Preserve;
                style.scroll_x = true;
                style.padding = Edges::all(10.0);
                style.background = Some(ffcrate::ColorRole::Field.resolve(theme));
            }
            "p" if !lesson => style.margin.bottom = em * 0.55,
            "blockquote" => {
                style.padding.left = em * 0.75;
                style.margin.bottom = em * 0.45;
                style.text.italic = true;
            }
            "center" => style.align = TextAlign::Center,
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = usize::from(tag.as_bytes()[1] - b'1');
                style.text.size = Some(em * [2.0, 1.6, 1.35, 1.18, 1.03, 0.9][level]);
                style.text.bold = Some(true);
                style.margin.top = em * 0.38;
                style.margin.bottom = em * 0.25;
            }
            _ => {}
        }
        if element.attribute("hidden").is_some() {
            style.display = Display::None;
        }
        if let Some(value) = element.attribute("dir") {
            style.direction = direction(value).or(style.direction);
        }
        if let Some(value) = element.attribute("align") {
            style.align = alignment(value).unwrap_or(style.align);
        }
        if let Some(value) = element.attribute("color") {
            style.text.color = color(value).or(style.text.color);
        }
        if let Some(value) = element.attribute("bgcolor") {
            style.background = color(value);
        }
        if let Some(value) = element.attribute("face") {
            style.font = family(value);
        }
        style.width = element
            .attribute("width")
            .and_then(|value| length(value, width, em, root_em));
        style.height = element
            .attribute("height")
            .and_then(|value| length(value, width, em, root_em));
        if lesson {
            if element.has_class("hide-mobile") {
                style.display = Display::None;
            }
            if let Some(value) = element.attribute("data-direction") {
                style.align = alignment(value).unwrap_or(style.align);
                style.direction = direction(value).or(style.direction);
            }
            if [
                "container",
                "scrollable-wrapper",
                "scrollable",
                "rme-table",
                "u_content_image",
                "v-src-width",
            ]
            .iter()
            .any(|class| element.has_class(class))
            {
                style.width = Some(width);
            }
            if element.has_class("notice-block") {
                style.padding = Edges::axes(14.0, 8.0);
                style.margin = Edges::axes(0.0, 8.0);
                style.radius = 5.0;
                style.background = Some(ffcrate::ColorRole::Selection.resolve(theme));
            }
            for (class, role) in [
                ("info", ffcrate::ColorRole::Info),
                ("tip", ffcrate::ColorRole::Positive),
                ("warning", ffcrate::ColorRole::Danger),
            ] {
                if element.has_class(class) {
                    style.background = Some(role.resolve(theme).with_alpha(42));
                }
            }
        }
        style
    }

    pub fn apply(&mut self, property: &str, value: &str, width: f32, rem: f32) {
        let em = self.text.size.unwrap_or(rem);
        let length = |v: &str| length(v, width, em, rem);
        match property {
            "display" => {
                self.display = match value {
                    "none" => Display::None,
                    "inline" => Display::Inline,
                    "inline-block" | "inline-flex" | "inline-grid" => Display::InlineBlock,
                    "flex" => Display::Flex,
                    "grid" => Display::Grid,
                    "block" | "list-item" | "table" | "table-cell" | "table-row" => Display::Block,
                    _ => self.display,
                }
            }
            "color" => self.text.color = color(value).or(self.text.color),
            "background" | "background-color" => {
                self.background = color(value).or(self.background);
                if self.display == Display::Inline {
                    self.text.highlight = self.background.or(self.text.highlight);
                }
            }
            "font-family" => self.font = family(value).or_else(|| self.font.clone()),
            "font-size" => {
                if let Some(value) = crate::styles::length(value, em, em, rem) {
                    self.text.size = Some(value.clamp(6.0, 256.0));
                }
            }
            "font-weight" => match value {
                "bold" | "bolder" | "semibold" => self.text.bold = Some(true),
                "normal" | "lighter" | "medium" => self.text.bold = Some(false),
                value => {
                    if let Ok(value) = value.parse::<u16>() {
                        self.text.bold = Some(value >= 600);
                    }
                }
            },
            "font-style" => self.text.italic = matches!(value, "italic" | "oblique"),
            "text-decoration" | "text-decoration-line" => {
                if value == "none" {
                    self.text.underline = false;
                    self.text.strike = false;
                } else {
                    self.text.underline |= value
                        .split_ascii_whitespace()
                        .any(|token| token == "underline");
                    self.text.strike |= value
                        .split_ascii_whitespace()
                        .any(|token| token == "line-through");
                }
            }
            "vertical-align" => {
                self.text.script = match value {
                    "sub" => TextScript::Sub,
                    "super" => TextScript::Sup,
                    "baseline" => TextScript::Normal,
                    _ => self.text.script,
                }
            }
            "line-height" => {
                self.line_height = if value == "normal" {
                    None
                } else {
                    value
                        .parse::<f32>()
                        .ok()
                        .map(|factor| factor * em)
                        .or_else(|| crate::styles::length(value, em, em, rem))
                        .filter(|value| value.is_finite() && *value > 0.0)
                }
            }
            "text-align" => self.align = alignment(value).unwrap_or(self.align),
            "direction" => self.direction = direction(value).or(self.direction),
            "white-space" => {
                self.space = match value {
                    "pre" => WhiteSpace::Preserve,
                    "pre-wrap" | "break-spaces" => WhiteSpace::PreWrap,
                    "pre-line" => WhiteSpace::PreLine,
                    "nowrap" => WhiteSpace::NoWrap,
                    "normal" => WhiteSpace::Normal,
                    _ => self.space,
                }
            }
            "width" => self.width = length(value),
            "max-width" => self.max_width = length(value),
            "height" => self.height = length(value),
            "margin" => edges(value, length, &mut self.margin),
            "padding" => edges(value, length, &mut self.padding),
            "margin-top" => {
                if let Some(value) = length(value) {
                    self.margin.top = value;
                }
            }
            "margin-right" => {
                if let Some(value) = length(value) {
                    self.margin.right = value;
                }
            }
            "margin-bottom" => {
                if let Some(value) = length(value) {
                    self.margin.bottom = value;
                }
            }
            "margin-left" => {
                if let Some(value) = length(value) {
                    self.margin.left = value;
                }
            }
            "padding-top" => {
                if let Some(value) = length(value) {
                    self.padding.top = value;
                }
            }
            "padding-right" => {
                if let Some(value) = length(value) {
                    self.padding.right = value;
                }
            }
            "padding-bottom" => {
                if let Some(value) = length(value) {
                    self.padding.bottom = value;
                }
            }
            "padding-left" => {
                if let Some(value) = length(value) {
                    self.padding.left = value;
                }
            }
            "border-radius" => {
                if let Some(value) = value.split_ascii_whitespace().next().and_then(length) {
                    self.radius = value;
                }
            }
            "border" | "border-color" => {
                self.border = color(value)
                    .or_else(|| value.split_ascii_whitespace().find_map(color))
                    .or(self.border)
            }
            "gap" => {
                if let Some(value) = value.split_ascii_whitespace().next().and_then(length) {
                    self.gap = value;
                }
            }
            "flex-direction" => {
                self.flex_direction = match value {
                    "row-reverse" => Direction::RowReverse,
                    "column" => Direction::Column,
                    "column-reverse" => Direction::ColumnReverse,
                    "row" => Direction::Row,
                    _ => self.flex_direction,
                }
            }
            "flex-wrap" => {
                self.wrap = match value {
                    "wrap" => FlexWrap::Wrap,
                    "wrap-reverse" => FlexWrap::WrapReverse,
                    "nowrap" => FlexWrap::NoWrap,
                    _ => self.wrap,
                }
            }
            "justify-content" => {
                self.justify = match value {
                    "center" => Distribution::Center,
                    "flex-end" | "end" => Distribution::End,
                    "space-between" => Distribution::SpaceBetween,
                    "space-evenly" => Distribution::SpaceEvenly,
                    "space-around" => Distribution::SpaceAround,
                    "start" | "flex-start" => Distribution::Start,
                    _ => self.justify,
                }
            }
            "align-items" => {
                self.items = match value {
                    "center" => Align::Center,
                    "end" | "flex-end" => Align::End,
                    "stretch" => Align::Stretch,
                    "start" | "flex-start" => Align::Start,
                    _ => self.items,
                }
            }
            "list-style" | "list-style-type" => self.list_marker = Some(value.to_string()),
            "overflow" | "overflow-x" => self.scroll_x = matches!(value, "auto" | "scroll"),
            "object-fit" => {
                self.object_fit = match value {
                    "cover" => ffcrate::ImageFit::Cover,
                    "fill" => ffcrate::ImageFit::Stretch,
                    "none" => ffcrate::ImageFit::None,
                    "scale-down" => ffcrate::ImageFit::ScaleDown,
                    "contain" => ffcrate::ImageFit::Contain,
                    _ => self.object_fit,
                }
            }
            _ => {}
        }
    }
}

fn family(value: &str) -> Option<String> {
    let name = value.split(',').next()?.trim().trim_matches(['\'', '"']);
    (!name.is_empty()
        && name.len() <= 96
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')))
    .then(|| name.to_string())
}

pub(crate) fn length(value: &str, reference: f32, em: f32, rem: f32) -> Option<f32> {
    let value = value.trim();
    let (raw, scale) = [
        ("rem", rem),
        ("px", 1.0),
        ("pt", 4.0 / 3.0),
        ("em", em),
        ("%", reference / 100.0),
    ]
    .into_iter()
    .find_map(|(unit, scale)| value.strip_suffix(unit).map(|raw| (raw, scale)))
    .unwrap_or((value, 1.0));
    let number = raw.trim().parse::<f32>().ok()? * scale;
    (number.is_finite() && number >= 0.0).then_some(number.min(24_000.0))
}

fn edges(input: &str, length: impl Fn(&str) -> Option<f32>, edges: &mut Edges) {
    let values = input
        .split_ascii_whitespace()
        .map(length)
        .collect::<Option<Vec<_>>>();
    if let Some(values) = values {
        match values.as_slice() {
            [all] => *edges = Edges::all(*all),
            [vertical, horizontal] => *edges = Edges::axes(*horizontal, *vertical),
            [top, horizontal, bottom] => {
                *edges = Edges {
                    top: *top,
                    right: *horizontal,
                    bottom: *bottom,
                    left: *horizontal,
                }
            }
            [top, right, bottom, left] => {
                *edges = Edges {
                    top: *top,
                    right: *right,
                    bottom: *bottom,
                    left: *left,
                }
            }
            _ => {}
        }
    }
}

fn direction(value: &str) -> Option<TextDirection> {
    match value {
        "rtl" => Some(TextDirection::Rtl),
        "ltr" => Some(TextDirection::Ltr),
        _ => None,
    }
}

fn alignment(value: &str) -> Option<TextAlign> {
    Some(match value {
        "left" => TextAlign::Left,
        "right" => TextAlign::Right,
        "center" => TextAlign::Center,
        "start" | "justify" => TextAlign::Start,
        "end" => TextAlign::End,
        _ => return None,
    })
}

fn color(value: &str) -> Option<Color> {
    let mut channels = [0, 0, 0, 255];
    if let Some(hex) = value.strip_prefix('#') {
        if !hex.is_ascii() {
            return None;
        }
        match hex.len() {
            3 | 4 => {
                for (at, digit) in hex.bytes().enumerate() {
                    channels[at] = (digit as char).to_digit(16)? as u8 * 17;
                }
            }
            6 | 8 => {
                for at in (0..hex.len()).step_by(2) {
                    channels[at / 2] = u8::from_str_radix(&hex[at..at + 2], 16).ok()?;
                }
            }
            _ => return None,
        }
        return Some(Color::rgba(
            channels[0],
            channels[1],
            channels[2],
            channels[3],
        ));
    }
    if let Some(rgb) = value
        .strip_prefix("rgb(")
        .or_else(|| value.strip_prefix("rgba("))
        .and_then(|v| v.strip_suffix(')'))
    {
        let values: Vec<_> = rgb
            .split(|c: char| c.is_ascii_whitespace() || matches!(c, ',' | '/'))
            .filter(|s| !s.is_empty())
            .collect();
        if !(3..=4).contains(&values.len()) {
            return None;
        }
        for (i, number) in values.iter().enumerate() {
            let percentage = number.strip_suffix('%');
            let amount = percentage
                .unwrap_or(number)
                .parse::<f32>()
                .ok()
                .filter(|f| f.is_finite())?;
            let scale = if percentage.is_some() {
                2.55
            } else if i == 3 {
                255.0
            } else {
                1.0
            };
            channels[i] = (amount * scale + 0.5).clamp(0.0, 255.0) as u8;
        }
        return Some(Color::rgba(
            channels[0],
            channels[1],
            channels[2],
            channels[3],
        ));
    }
    Some(match value.to_ascii_lowercase().as_str() {
        "transparent" => Color::rgba(0, 0, 0, 0),
        "black" => Color::rgb(0, 0, 0),
        "white" => Color::rgb(255, 255, 255),
        "red" => Color::rgb(255, 0, 0),
        "green" => Color::rgb(0, 128, 0),
        "blue" => Color::rgb(0, 0, 255),
        "yellow" => Color::rgb(255, 255, 0),
        "orange" => Color::rgb(255, 165, 0),
        "purple" => Color::rgb(128, 0, 128),
        "gray" | "grey" => Color::rgb(128, 128, 128),
        "silver" => Color::rgb(192, 192, 192),
        "navy" => Color::rgb(0, 0, 128),
        "teal" => Color::rgb(0, 128, 128),
        "lime" => Color::rgb(0, 255, 0),
        "maroon" => Color::rgb(128, 0, 0),
        "olive" => Color::rgb(128, 128, 0),
        "fuchsia" | "magenta" => Color::rgb(255, 0, 255),
        "aqua" | "cyan" => Color::rgb(0, 255, 255),
        "rebeccapurple" => Color::rgb(102, 51, 153),
        _ => return None,
    })
}

#[derive(Clone)]
pub(crate) struct Rule {
    pub selector: String,
    pub declarations: String,
}

pub(crate) fn stylesheet(input: &str, rules: &mut Vec<Rule>) {
    let mut input = input;
    while let Some((names, body)) = input.split_once('{') {
        let Some((declarations, rest)) = body.split_once('}') else {
            break;
        };
        input = rest;
        if rules.len() >= 512 {
            break;
        }
        for selector in names
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 256)
        {
            if !selector.starts_with('@') {
                rules.push(Rule {
                    selector: selector.to_string(),
                    declarations: declarations.to_string(),
                });
            }
        }
    }
}

pub(crate) fn specificity(
    selector: &str,
    element: &Element,
    ancestors: &[&Element],
) -> Option<(usize, usize, usize)> {
    let mut parts = selector.split_ascii_whitespace().rev();
    let subject = parts.next()?;
    let mut priority = matches_simple(subject, element)?;
    let mut parents = ancestors.iter().rev();
    while let Some(part) = parts.next() {
        let matched = if part == ">" {
            matches_simple(parts.next()?, parents.next()?)?
        } else {
            parents.find_map(|ancestor| matches_simple(part, ancestor))?
        };
        priority = (
            priority.0 + matched.0,
            priority.1 + matched.1,
            priority.2 + matched.2,
        );
    }
    Some(priority)
}

fn matches_simple(selector: &str, element: &Element) -> Option<(usize, usize, usize)> {
    let mut priority = (0, 0, 0);
    let end = selector.find(['.', '#', '[']).unwrap_or(selector.len());
    let (tag, mut modifiers) = selector.split_at(end);
    if !tag.is_empty() && tag != "*" {
        if !tag.eq_ignore_ascii_case(&element.tag) {
            return None;
        }
        priority.2 += 1;
    }
    while !modifiers.is_empty() {
        let operator = modifiers.as_bytes()[0];
        modifiers = &modifiers[1..];
        if operator == b'[' {
            let (attribute, next) = modifiers.split_once(']')?;
            let (name, value) = attribute
                .split_once('=')
                .map_or((attribute, None), |(name, value)| (name, Some(value)));
            let actual = element.attribute(name.trim())?;
            if value.is_some_and(|value| actual != value.trim().trim_matches(['\'', '"'])) {
                return None;
            }
            priority.1 += 1;
            modifiers = next;
        } else {
            let end = modifiers.find(['.', '#', '[']).unwrap_or(modifiers.len());
            let (name, next) = modifiers.split_at(end);
            if name.is_empty() {
                return None;
            }
            match operator {
                b'.' if element.has_class(name) => priority.1 += 1,
                b'#' if element.attribute("id") == Some(name) => priority.0 += 1,
                _ => return None,
            }
            modifiers = next;
        }
    }
    Some(priority)
}
