use alloc::{vec, vec::Vec};

use crate::{
    Canvas, Color, FontTraits, Inline, InlineImage, Node, RichDocument, Size, TextAlign, TextBlock,
    TextScript, TextStyle, layout,
};

pub(crate) struct RichLayout<'a> {
    pub lines: Vec<Line<'a>>,
}

pub(crate) struct Line<'a> {
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub stops: Vec<(usize, f32)>,
    pub pieces: Vec<Piece<'a>>,
}

impl Line<'_> {
    fn new(y: f32, height: f32, offset: usize) -> Self {
        Self {
            y,
            width: 0.0,
            height,
            stops: vec![(offset, 0.0)],
            pieces: Vec::new(),
        }
    }
}

pub(crate) struct Piece<'a> {
    pub start: usize,
    pub end: usize,
    pub x: f32,
    pub size: Size,
    pub content: Content<'a>,
    run: usize,
}

#[derive(Clone, Copy)]
pub(crate) enum Content<'a> {
    Text {
        value: &'a str,
        style: ResolvedStyle,
        href: Option<&'a str>,
    },
    Image(&'a InlineImage),
    Widget(&'a Node),
}

#[derive(Clone, Copy)]
pub(crate) struct ResolvedStyle {
    pub foreground: Color,
    pub highlight: Option<Color>,
    pub traits: FontTraits,
    pub underline: bool,
    pub strike: bool,
    pub shift: f32,
    pub font_size: f32,
}

impl ResolvedStyle {
    fn new(node: &Node, style: TextStyle, link: bool) -> Self {
        let heading = match style.block {
            TextBlock::Heading(level) => {
                Some([29.0, 24.0, 21.0, 18.0, 16.0, 15.0][usize::from(level.clamp(1, 6) - 1)])
            }
            _ => None,
        };
        let size = style
            .size
            .filter(|size| size.is_finite())
            .or(heading)
            .unwrap_or(node.style.font_size)
            .clamp(6.0, 256.0);
        let (font_size, shift) = match style.script {
            TextScript::Normal => (size, 0.0),
            TextScript::Sub => ((size * 0.72).max(6.0), size * 0.16),
            TextScript::Sup => ((size * 0.72).max(6.0), -size * 0.28),
        };
        Self {
            foreground: style.color.unwrap_or(if link {
                crate::ColorRole::Info.resolve(node.style.theme.unwrap_or_default())
            } else {
                node.style.foreground
            }),
            highlight: style.highlight,
            traits: FontTraits {
                bold: style.bold.unwrap_or(node.style.bold || heading.is_some()),
                italic: style.italic,
                monospace: style.code || style.block == TextBlock::Code,
            },
            underline: style.underline || link,
            strike: style.strike,
            shift,
            font_size,
        }
    }
    fn height(self) -> f32 {
        layout::round_up(self.font_size * 1.32) as f32
    }
}

pub(crate) fn measure<'a>(
    node: &Node,
    document: &'a RichDocument,
    width: f32,
    canvas: &mut dyn Canvas,
) -> RichLayout<'a> {
    let height = layout::line_height(node);
    let mut lines = Vec::new();
    let mut line = Line::new(0.0, height, 0);
    let mut offset = 0;
    let wrap = node.style.wrap && width > 0.0;
    for (run, inline) in document.items().iter().enumerate() {
        match inline {
            Inline::Text { text, style } | Inline::Link { text, style, .. } => {
                let href = if let Inline::Link { destination, .. } = inline {
                    Some(destination.as_str())
                } else {
                    None
                };
                let style = ResolvedStyle::new(node, *style, matches!(inline, Inline::Link { .. }));
                let mut text_start = 0;
                for (index, ch) in text.char_indices() {
                    let next = index + ch.len_utf8();
                    let start = offset + index;
                    if ch == '\n' {
                        new_line(&mut lines, &mut line, height, offset + next);
                        text_start = next;
                        continue;
                    }
                    let mut extend = line
                        .pieces
                        .last()
                        .filter(|piece| piece.run == run && piece.end == start);
                    let mut x = extend.map_or(line.width, |piece| piece.x);
                    let mut value = &text[text_start..next];
                    let mut w = canvas.measure_styled_text(
                        value,
                        &node.style.font,
                        style.font_size,
                        style.traits,
                    );
                    if wrap && x + w > width && line.width > 0.0 {
                        new_line(&mut lines, &mut line, height, start);
                        text_start = index;
                        value = &text[index..next];
                        w = canvas.measure_styled_text(
                            value,
                            &node.style.font,
                            style.font_size,
                            style.traits,
                        );
                        extend = None;
                        x = 0.0;
                    }
                    let size = Size::new(w, style.height());
                    let content = Content::Text { value, style, href };
                    if extend.is_some() {
                        let piece = line.pieces.last_mut().unwrap();
                        piece.end = offset + next;
                        piece.size = size;
                        piece.content = content;
                    } else {
                        line.pieces.push(Piece {
                            start,
                            end: offset + next,
                            x,
                            size,
                            content,
                            run,
                        });
                    }
                    line.height = line.height.max(size.height);
                    line.width = x + w;
                    line.stops.push((offset + next, line.width));
                }
            }
            Inline::Image(image) => {
                add_object(
                    &mut lines,
                    &mut line,
                    run,
                    offset,
                    image.size,
                    Content::Image(image),
                    height,
                    if wrap { width } else { f32::INFINITY },
                );
            }
            Inline::Widget { node, size, .. } => {
                add_object(
                    &mut lines,
                    &mut line,
                    run,
                    offset,
                    *size,
                    Content::Widget(node),
                    height,
                    if wrap { width } else { f32::INFINITY },
                );
            }
        }
        offset += inline.len();
    }
    lines.push(line);
    if node.kind() == crate::NodeKind::Text && width.is_finite() {
        #[cfg(feature = "i18n")]
        let rtl = node.reading_direction == Some(crate::i18n::TextDirection::Rtl);
        #[cfg(not(feature = "i18n"))]
        let rtl = false;
        let factor = match node.text_align {
            TextAlign::Center => 0.5,
            TextAlign::Right => 1.0,
            TextAlign::Left => 0.0,
            TextAlign::Start => {
                if rtl {
                    1.0
                } else {
                    0.0
                }
            }
            TextAlign::End => {
                if rtl {
                    0.0
                } else {
                    1.0
                }
            }
        };
        for line in &mut lines {
            let shift = (width - line.width).max(0.0) * factor;
            for piece in &mut line.pieces {
                piece.x += shift;
            }
        }
    }
    RichLayout { lines }
}

fn new_line<'a>(lines: &mut Vec<Line<'a>>, line: &mut Line<'a>, height: f32, offset: usize) {
    let next = Line::new(line.y + line.height, height, offset);
    lines.push(core::mem::replace(line, next));
}

#[allow(clippy::too_many_arguments)]
fn add_object<'a>(
    lines: &mut Vec<Line<'a>>,
    line: &mut Line<'a>,
    run: usize,
    start: usize,
    size: Size,
    content: Content<'a>,
    height: f32,
    width: f32,
) {
    if line.width + size.width > width && line.width > 0.0 {
        new_line(lines, line, height, start);
    }
    let end = start + '\u{fffc}'.len_utf8();
    line.pieces.push(Piece {
        start,
        end,
        x: line.width,
        size,
        content,
        run,
    });
    line.width += size.width;
    line.height = line.height.max(size.height);
    line.stops.push((end, line.width));
}

impl RichLayout<'_> {
    pub(crate) fn size(&self) -> Size {
        let width = self.lines.iter().map(|line| line.width).fold(0.0, f32::max);
        let height = self.lines.last().map_or(0.0, |line| line.y + line.height);
        Size::new(width, height)
    }
}
