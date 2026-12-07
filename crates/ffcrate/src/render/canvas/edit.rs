use alloc::{borrow::ToOwned, string::String, vec::Vec};
use core::ops::Range;

use crate::{
    Inline, Node, NodeKind, Point, RichChange, RichCommand, RichDocument, TextStyle,
    text::rich::image_size,
};

pub(super) struct Edit {
    pub text: String,
    pub caret: usize,
    pub anchor: usize,
    pub x_offset: f32,
    pub y_offset: f32,
    pub scroll_limit: Point,
    pub follow_caret: bool,
    rich: Option<RichBuffer>,
    multiline: bool,
    inherited_bold: bool,
    mask: Option<String>,
    telephone: bool,
}

struct RichBuffer {
    document: RichDocument,
    typing: Option<TextStyle>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
}

struct Snapshot {
    document: RichDocument,
    typing: Option<TextStyle>,
    caret: usize,
    anchor: usize,
}

impl Edit {
    pub(super) fn new(node: &Node) -> Self {
        let multiline = node.kind == NodeKind::TextArea;
        let rich = node.document.clone().map(|document| RichBuffer {
            document: document.cleaned(multiline),
            typing: None,
            undo: Vec::new(),
            redo: Vec::new(),
        });
        let text = rich
            .as_ref()
            .map_or_else(|| node.text.clone(), |rich| rich.document.logical_text());
        Self {
            caret: text.len(),
            anchor: text.len(),
            text,
            x_offset: 0.0,
            y_offset: 0.0,
            scroll_limit: Point::default(),
            follow_caret: true,
            rich,
            multiline,
            inherited_bold: node.style.bold,
            mask: node.input_mask.clone(),
            telephone: node
                .input_options
                .is_some_and(|options| options.kind == crate::InputKind::Phone),
        }
    }

    pub(super) fn sync(&mut self, node: &Node) {
        if self.rich.is_some() != node.document.is_some()
            || self.multiline != (node.kind == NodeKind::TextArea)
        {
            *self = Self::new(node);
        }
        if node.input_options.is_some() && self.rich.is_none() && self.text != node.text {
            let adjust = |position| {
                if self.telephone {
                    phone_position(&self.text, position, &node.text)
                } else {
                    position
                }
            };
            let (caret, anchor) = (adjust(self.caret), adjust(self.anchor));
            self.text.clone_from(&node.text);
            self.step(anchor, false);
            self.step(caret, true);
        }
        self.inherited_bold = node.style.bold;
        self.mask.clone_from(&node.input_mask);
        self.telephone = node
            .input_options
            .is_some_and(|options| options.kind == crate::InputKind::Phone);
    }

    pub(super) fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    /// Layout uses the live value of an editor with local state. The plain
    /// value of a controlled Field has already been supplied by its model.
    pub(super) fn measure_content(&self, node: &mut Node) {
        if !self.multiline {
            return;
        }
        match (&mut node.document, self.document()) {
            (Some(target), Some(document)) => target.clone_from(document),
            (None, None) if node.input_options.is_none() => node.text.clone_from(&self.text),
            _ => {}
        }
    }

    pub(super) fn document(&self) -> Option<&RichDocument> {
        self.rich.as_ref().map(|rich| &rich.document)
    }

    pub(super) fn change(&self) -> Option<RichChange> {
        let rich = self.rich.as_ref()?;
        let range = self.selection();
        Some(RichChange {
            document: rich.document.clone(),
            anchor: self.anchor,
            caret: self.caret,
            style: rich
                .typing
                .unwrap_or_else(|| rich.document.style_for(range)),
        })
    }

    pub(super) fn copy(&self) -> (String, Option<RichDocument>) {
        let range = self.selection();
        if let Some(rich) = self.rich.as_ref() {
            let selection = rich.document.slice(range);
            (selection.plain_text(), Some(selection))
        } else {
            (self.text[range].to_owned(), None)
        }
    }

    pub(super) fn replace(&mut self, text: &str) {
        if let Some(rich) = self.rich.as_ref() {
            let style = rich
                .typing
                .unwrap_or_else(|| rich.document.style_for(self.selection()));
            self.insert(RichDocument::new().span(text, style));
        } else if let Some(mask) = &self.mask {
            let result =
                crate::mask::Pattern::new(mask).replace(&self.text, self.selection(), text);
            self.text = result.text;
            self.step(result.caret, false);
        } else {
            let range = self.selection();
            let start = range.start;
            self.text.replace_range(range, text);
            self.caret = start + text.len();
            self.anchor = self.caret;
        }
    }

    pub(super) fn erase(&mut self, backwards: bool) -> bool {
        if self.selection().is_empty() {
            if let Some(mask) = self.mask.as_ref().filter(|_| self.rich.is_none()) {
                let result =
                    crate::mask::Pattern::new(mask).erase(&self.text, self.caret, backwards);
                let changed = result.text != self.text;
                self.text = result.text;
                self.step(result.caret, false);
                return changed;
            }
            self.anchor = self.deletion_edge(backwards);
        }
        if self.selection().is_empty() {
            return false;
        }
        self.replace("");
        true
    }

    fn deletion_edge(&self, backwards: bool) -> usize {
        if !self.telephone {
            return if backwards {
                self.left(self.caret)
            } else {
                self.right(self.caret)
            };
        }
        let editable = |ch| crate::mask::decimal(ch).is_some() || ch == '+';
        if backwards {
            self.text[..self.caret]
                .char_indices()
                .rev()
                .find(|&(_, ch)| editable(ch))
                .map_or(0, |(index, _)| index)
        } else {
            self.text[self.caret..]
                .char_indices()
                .find(|&(_, ch)| editable(ch))
                .map_or(self.text.len(), |(index, ch)| {
                    self.caret + index + ch.len_utf8()
                })
        }
    }

    fn insert(&mut self, document: RichDocument) -> bool {
        self.insert_at(self.selection(), document)
    }

    fn insert_at(&mut self, range: Range<usize>, document: RichDocument) -> bool {
        let document = document.cleaned(self.multiline);
        if document.is_empty() && range.is_empty() {
            return false;
        }
        let start = range.start;
        let inserted = document.items().iter().map(Inline::len).sum::<usize>();
        let Some(rich) = self.rich.as_mut() else {
            return false;
        };
        rich.remember(self.caret, self.anchor);
        rich.document.replace(range, document);
        self.text = rich.document.logical_text();
        self.caret = start + inserted;
        self.anchor = self.caret;
        self.follow_caret = true;
        true
    }

    pub(super) fn apply(&mut self, command: RichCommand) -> bool {
        let selection = self.selection();
        let Some(rich) = self.rich.as_mut() else {
            return false;
        };
        self.follow_caret = true;
        match command {
            RichCommand::Insert(document) => return self.insert(document),
            RichCommand::ReplaceDocument(document) => {
                let changed = self.insert_at(0..self.text.len(), document);
                if changed {
                    self.rich.as_mut().unwrap().typing = None;
                }
                return changed;
            }
            RichCommand::SelectAll => {
                self.anchor = 0;
                self.caret = self.text.len();
                rich.typing = None;
                return false;
            }
            RichCommand::Undo | RichCommand::Redo => {
                let redo = command == RichCommand::Redo;
                let old = if redo {
                    rich.redo.pop()
                } else {
                    rich.undo.pop()
                };
                let Some(old) = old else {
                    return false;
                };
                let current = rich.snapshot(self.caret, self.anchor);
                if redo {
                    rich.undo.push(current);
                } else {
                    rich.redo.push(current);
                }
                rich.document = old.document;
                rich.typing = old.typing;
                self.caret = old.caret;
                self.anchor = old.anchor;
                self.text = rich.document.logical_text();
            }
            RichCommand::ImageSize(_) | RichCommand::ImageFit(_) | RichCommand::ImageCrop(_) => {
                let Some(index) = rich.document.image_index(selection) else {
                    return false;
                };
                rich.remember(self.caret, self.anchor);
                let Inline::Image(image) = &mut rich.document.items[index] else {
                    unreachable!()
                };
                match command {
                    RichCommand::ImageSize(size) => image.size = image_size(size),
                    RichCommand::ImageFit(fit) => image.fit = fit,
                    RichCommand::ImageCrop(crop) => {
                        image.crop = crate::ImageCrop::new(crop.x, crop.y, crop.width, crop.height)
                    }
                    _ => unreachable!(),
                }
            }
            _ => {
                let current = rich
                    .typing
                    .unwrap_or_else(|| rich.document.style_for(selection.clone()));
                let update = |style: &mut TextStyle| match command {
                    RichCommand::Color(color) => style.color = color,
                    RichCommand::Highlight(color) => style.highlight = color,
                    RichCommand::FontSize(size) => {
                        style.size = Some(if size.is_finite() {
                            size.clamp(6.0, 256.0)
                        } else {
                            15.0
                        })
                    }
                    RichCommand::ToggleBold => {
                        style.bold = Some(!current.bold.unwrap_or(self.inherited_bold))
                    }
                    RichCommand::ClearFormatting => *style = TextStyle::default(),
                    _ => unreachable!(),
                };
                if selection.is_empty() {
                    let mut style = current;
                    update(&mut style);
                    rich.typing = Some(style);
                    return false;
                }
                rich.remember(self.caret, self.anchor);
                rich.document.format(selection, update);
                rich.typing = None;
            }
        }
        true
    }

    pub(super) fn step(&mut self, next: usize, extend: bool) {
        let mut boundary = next.min(self.text.len());
        while !self.text.is_char_boundary(boundary) {
            boundary -= 1;
        }
        self.caret = boundary;
        if !extend {
            self.anchor = boundary;
        }
        self.follow_caret = true;
        if let Some(rich) = &mut self.rich {
            rich.typing = None;
        }
    }

    pub(super) fn scroll(&mut self, delta: Point) -> bool {
        let x = (self.x_offset + delta.x).clamp(0.0, self.scroll_limit.x);
        let y = (self.y_offset + delta.y).clamp(0.0, self.scroll_limit.y);
        if (x, y) == (self.x_offset, self.y_offset) {
            return false;
        }
        (self.x_offset, self.y_offset) = (x, y);
        self.follow_caret = false;
        true
    }

    pub(super) fn left(&self, from: usize) -> usize {
        self.text[..from]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    pub(super) fn right(&self, from: usize) -> usize {
        from + self.text[from..].chars().next().map_or(0, char::len_utf8)
    }
}

fn phone_position(previous: &str, position: usize, formatted: &str) -> usize {
    let digit = |ch| crate::mask::decimal(ch).is_some();
    let remaining = previous[position..].chars().filter(|&ch| digit(ch)).count();
    if position == 0 {
        return 0;
    }
    if remaining == 0 {
        return formatted.len();
    }
    formatted
        .char_indices()
        .rev()
        .filter(|&(_, ch)| digit(ch))
        .nth(remaining - 1)
        .map_or(0, |(index, _)| index)
}

impl RichBuffer {
    fn snapshot(&self, caret: usize, anchor: usize) -> Snapshot {
        Snapshot {
            document: self.document.clone(),
            typing: self.typing,
            caret,
            anchor,
        }
    }
    fn remember(&mut self, caret: usize, anchor: usize) {
        if self.undo.len() >= 64 {
            self.undo.remove(0);
        }
        self.undo.push(self.snapshot(caret, anchor));
        self.redo.clear();
    }
}
