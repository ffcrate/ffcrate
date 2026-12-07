use alloc::{boxed::Box, string::String, vec::Vec};
use core::ops::Range;

use crate::{Color, ImageFit, Node, Size};

const OBJECT: &str = "\u{fffc}";

/// Overrides inherited from the enclosing Input, TextArea or Text node.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextStyle {
    pub color: Option<Color>,
    pub highlight: Option<Color>,
    pub size: Option<f32>,
    pub bold: Option<bool>,
    pub italic: bool,
    pub code: bool,
    pub block: TextBlock,
    pub underline: bool,
    pub strike: bool,
    pub script: TextScript,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextScript {
    #[default]
    Normal,
    Sub,
    Sup,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
    Left,
    Right,
}

/// Optional paragraph semantics on styled runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextBlock {
    #[default]
    Plain,
    Heading(u8),
    Quote,
    ListItem,
    Code,
}

/// Crop in image coordinates, measured from the top left in fractions of
/// the original width and height.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct ImageCrop {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl ImageCrop {
    pub const FULL: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };

    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        let x = finite(x, 0.0).clamp(0.0, 0.99);
        let y = finite(y, 0.0).clamp(0.0, 0.99);
        Self {
            x,
            y,
            width: finite(width, 1.0).clamp((1.0 - x).min(0.01), 1.0 - x),
            height: finite(height, 1.0).clamp((1.0 - y).min(0.01), 1.0 - y),
        }
    }
}

impl Default for ImageCrop {
    fn default() -> Self {
        Self::FULL
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InlineImage {
    pub source: String,
    /// The original Markdown destination, when it was resolved to a local asset.
    pub markdown_source: Option<String>,
    pub alt: String,
    pub size: Size,
    pub crop: ImageCrop,
    pub fit: ImageFit,
}

impl InlineImage {
    pub fn new(source: impl Into<String>, size: Size) -> Self {
        Self {
            source: source.into(),
            markdown_source: None,
            alt: String::new(),
            size: image_size(size),
            crop: ImageCrop::FULL,
            fit: ImageFit::Contain,
        }
    }

    pub fn alt(mut self, alt: impl Into<String>) -> Self {
        self.alt = alt.into();
        self
    }
    pub fn fit(mut self, fit: ImageFit) -> Self {
        self.fit = fit;
        self
    }
    pub fn crop(mut self, crop: ImageCrop) -> Self {
        self.crop = ImageCrop::new(crop.x, crop.y, crop.width, crop.height);
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Inline {
    Text {
        text: String,
        style: TextStyle,
    },
    Link {
        text: String,
        destination: String,
        style: TextStyle,
    },
    Image(InlineImage),
    Widget {
        node: Box<Node>,
        size: Size,
        label: String,
    },
}

impl Inline {
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Text { text, .. } | Self::Link { text, .. } => text.len(),
            _ => OBJECT.len(),
        }
    }

    fn style_text_mut(&mut self) -> Option<(&mut String, &mut TextStyle)> {
        match self {
            Self::Text { text, style } | Self::Link { text, style, .. } => Some((text, style)),
            _ => None,
        }
    }

    fn with_text(&self, text: String) -> Self {
        match self {
            Self::Text { style, .. } => Self::Text {
                text,
                style: *style,
            },
            Self::Link {
                style, destination, ..
            } => Self::Link {
                text,
                style: *style,
                destination: destination.clone(),
            },
            _ => unreachable!(),
        }
    }
}

/// Text runs and inline objects. Selection offsets are UTF-8 byte offsets
/// in logical_text(). An image or widget takes one U+FFFC character.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RichDocument {
    pub(crate) items: Vec<Inline>,
}

impl RichDocument {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn text(self, text: impl Into<String>) -> Self {
        self.span(text, TextStyle::default())
    }
    pub fn span(mut self, text: impl Into<String>, style: TextStyle) -> Self {
        self.push(Inline::Text {
            text: text.into(),
            style,
        });
        self
    }
    pub fn link(
        mut self,
        text: impl Into<String>,
        destination: impl Into<String>,
        style: TextStyle,
    ) -> Self {
        self.push(Inline::Link {
            text: text.into(),
            destination: destination.into(),
            style,
        });
        self
    }
    pub fn image(mut self, mut image: InlineImage) -> Self {
        image.size = image_size(image.size);
        let crop = image.crop;
        self.push(Inline::Image(image.crop(crop)));
        self
    }
    pub fn widget(mut self, node: Node, size: Size, label: impl Into<String>) -> Self {
        self.push(Inline::Widget {
            node: Box::new(node),
            size: image_size(size),
            label: label.into(),
        });
        self
    }
    pub fn items(&self) -> &[Inline] {
        &self.items
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Replace a UTF-8 selection, preserving the inserted runs and attachments.
    pub fn replace_selection(&mut self, range: Range<usize>, value: Self) -> bool {
        let text = self.logical_text();
        if range.start > range.end
            || !text.is_char_boundary(range.start)
            || !text.is_char_boundary(range.end)
        {
            return false;
        }
        self.replace(range, value);
        true
    }

    pub fn logical_text(&self) -> String {
        let mut text = String::new();
        for item in &self.items {
            match item {
                Inline::Text { text: span, .. } | Inline::Link { text: span, .. } => {
                    text.push_str(span)
                }
                _ => text.push_str(OBJECT),
            }
        }
        text
    }

    pub fn plain_text(&self) -> String {
        let mut text = String::new();
        for item in &self.items {
            text.push_str(match item {
                Inline::Text { text, .. } | Inline::Link { text, .. } => text,
                Inline::Image(image) if !image.alt.is_empty() => &image.alt,
                Inline::Widget { label, .. } if !label.is_empty() => label,
                _ => OBJECT,
            });
        }
        text
    }

    pub(crate) fn cleaned(mut self, multiline: bool) -> Self {
        for item in &mut self.items {
            if let Some((text, style)) = item.style_text_mut() {
                *text = text
                    .replace("\r\n", "\n")
                    .replace('\r', "\n")
                    .replace('\t', "    ");
                if !multiline {
                    *text = text.replace('\n', " ");
                    style.block = TextBlock::Plain;
                }
                text.retain(|ch| !ch.is_control() || ch == '\n');
            }
        }
        self.merge_runs();
        self
    }

    pub(crate) fn replace(&mut self, range: Range<usize>, other: Self) {
        let start = self.split_at(range.start);
        let end = self.split_at(range.end);
        self.items.splice(start..end, other.items);
        self.merge_runs();
    }

    pub(crate) fn slice(&self, range: Range<usize>) -> Self {
        let mut result = Self::new();
        let mut start = 0;
        for item in &self.items {
            let end = start + item.len();
            let lower = range.start.max(start);
            let upper = range.end.min(end);
            if lower < upper {
                match item {
                    Inline::Text { text, .. } | Inline::Link { text, .. } => {
                        result.push(item.with_text(text[lower - start..upper - start].into()))
                    }
                    _ => result.push(item.clone()),
                }
            }
            start = end;
            if start >= range.end {
                break;
            }
        }
        result
    }

    pub(crate) fn format(&mut self, range: Range<usize>, update: impl Fn(&mut TextStyle)) {
        let start = self.split_at(range.start);
        let end = self.split_at(range.end);
        for item in &mut self.items[start..end] {
            if let Some((_, style)) = item.style_text_mut() {
                update(style);
            }
        }
        self.merge_runs();
    }

    pub(crate) fn style_for(&self, range: Range<usize>) -> TextStyle {
        let mut start = 0;
        for item in &self.items {
            let end = start + item.len();
            let touches = if range.is_empty() {
                range.start <= end
            } else {
                range.start < end && range.end > start
            };
            if touches {
                match item {
                    Inline::Text { style, .. } | Inline::Link { style, .. } => return *style,
                    _ => {}
                }
            }
            if range.end < end {
                break;
            }
            start = end;
        }
        TextStyle::default()
    }

    pub(crate) fn selected_image(&self, range: Range<usize>) -> Option<(usize, &InlineImage)> {
        let index = self.image_index(range)?;
        match &self.items[index] {
            Inline::Image(image) => Some((index, image)),
            _ => None,
        }
    }

    pub(crate) fn image_index(&self, range: Range<usize>) -> Option<usize> {
        let mut start = 0;
        for (index, item) in self.items.iter().enumerate() {
            let end = start + item.len();
            if matches!(item, Inline::Image(_)) && range.start == start && range.end == end {
                return Some(index);
            }
            start = end;
        }
        None
    }

    pub(crate) fn push(&mut self, item: Inline) {
        if item.len() == 0 {
            return;
        }
        let merged = match (self.items.last_mut(), &item) {
            (
                Some(Inline::Text {
                    text: previous,
                    style: before,
                }),
                Inline::Text { text, style },
            ) if before == style => Some((previous, text)),
            (
                Some(Inline::Link {
                    text: previous,
                    style: before,
                    destination: first,
                }),
                Inline::Link {
                    text,
                    style,
                    destination,
                },
            ) if before == style && first == destination => Some((previous, text)),
            _ => None,
        };
        if let Some((previous, text)) = merged {
            previous.push_str(text);
        } else {
            self.items.push(item);
        }
    }

    fn merge_runs(&mut self) {
        for item in core::mem::take(&mut self.items) {
            self.push(item);
        }
    }

    fn split_at(&mut self, offset: usize) -> usize {
        let mut start = 0;
        for index in 0..self.items.len() {
            if offset == start {
                return index;
            }
            let end = start + self.items[index].len();
            if offset < end {
                let item = &mut self.items[index];
                if let Some((text, _)) = item.style_text_mut() {
                    let tail = text.split_off(offset - start);
                    let rest = item.with_text(tail);
                    self.items.insert(index + 1, rest);
                }
                return index + 1;
            }
            start = end;
        }
        self.items.len()
    }
}

/// Snapshot sent for rich editor changes and selection events.
#[derive(Clone, Debug, PartialEq)]
pub struct RichChange {
    pub document: RichDocument,
    pub anchor: usize,
    pub caret: usize,
    pub style: TextStyle,
}

impl RichChange {
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
    pub fn image(&self) -> Option<&InlineImage> {
        self.document
            .selected_image(self.selection())
            .map(|(_, image)| image)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum RichCommand {
    Insert(RichDocument),
    ReplaceDocument(RichDocument),
    Color(Option<Color>),
    Highlight(Option<Color>),
    FontSize(f32),
    ToggleBold,
    ImageSize(Size),
    ImageFit(ImageFit),
    ImageCrop(ImageCrop),
    SelectAll,
    Undo,
    Redo,
    ClearFormatting,
}

pub(crate) fn image_size(size: Size) -> Size {
    Size::new(
        finite(size.width, 80.0).clamp(8.0, 4096.0),
        finite(size.height, 52.0).clamp(8.0, 4096.0),
    )
}

fn finite(value: f32, default: f32) -> f32 {
    if value.is_finite() { value } else { default }
}
