use alloc::vec::Vec;
use core::ops::Range;

use super::{Edit, InputLine, reveal};
use crate::{
    Canvas, Color, ColorRole, Node, Point, Rect, RichDocument,
    text::rich_layout::{self, Content, RichLayout},
};

pub(super) struct Painted {
    pub lines: Vec<InputLine>,
    pub images: Vec<(Rect, Range<usize>)>,
    pub widgets: Vec<(Node, Rect, usize)>,
    pub links: Vec<(Rect, usize, alloc::string::String)>,
    pub offset: Point,
    pub scroll_limit: Point,
}

pub(super) fn editor(
    node: &Node,
    area: Rect,
    edit: &Edit,
    focused: bool,
    caret_visible: bool,
    canvas: &mut dyn Canvas,
) -> Painted {
    let document = edit.document().expect("rich editor document");
    let theme = node.style.theme.unwrap_or_default();
    let layout = rich_layout::measure(node, document, area.width, canvas);
    let row = layout
        .lines
        .iter()
        .rfind(|row| row.stops[0].0 <= edit.caret)
        .unwrap();
    let caret_x = row
        .stops
        .iter()
        .find(|(byte, _)| *byte == edit.caret)
        .map_or(0.0, |(_, x)| *x);
    let size = layout.size();
    let limit = Point::new(
        (size.width - area.width + 2.0).max(0.0),
        (size.height - area.height).max(0.0),
    );
    let mut offset = Point::new(edit.x_offset, edit.y_offset);
    if focused && edit.follow_caret {
        offset.x = reveal(offset.x, caret_x, (area.width - 2.0).max(1.0));
        offset.y = reveal(offset.y, row.y, (area.height - row.height).max(1.0));
    }
    offset.x = offset.x.clamp(0.0, limit.x);
    offset.y = offset.y.clamp(0.0, limit.y);
    let selection = focused.then(|| edit.selection());
    let mut painted = draw(node, &layout, area, offset, selection.as_ref(), canvas);
    if document.is_empty() && !node.placeholder.is_empty() {
        canvas.push_clip(area);
        canvas.text(
            Point::new(area.x, area.y),
            &node.placeholder,
            &node.style.font,
            node.style.font_size,
            node.style.bold,
            ColorRole::Muted.resolve(theme),
        );
        canvas.pop_clip();
    }
    if focused && caret_visible && edit.anchor == edit.caret {
        let x = area.x + caret_x - offset.x;
        let y = area.y + row.y - offset.y;
        canvas.push_clip(area);
        canvas.fill(
            Rect::new(x, y + 1.0, 1.5, (row.height - 2.0).max(1.0)),
            ColorRole::Accent.resolve(theme),
            0.0,
        );
        canvas.pop_clip();
    }
    painted.scroll_limit = limit;
    painted
}

pub(super) fn read_only(
    node: &Node,
    document: &RichDocument,
    area: Rect,
    canvas: &mut dyn Canvas,
) -> Painted {
    let layout = rich_layout::measure(node, document, area.width, canvas);
    draw(node, &layout, area, Point::default(), None, canvas)
}

fn draw(
    node: &Node,
    layout: &RichLayout<'_>,
    area: Rect,
    offset: Point,
    selection: Option<&Range<usize>>,
    canvas: &mut dyn Canvas,
) -> Painted {
    let mut painted = Painted {
        lines: Vec::new(),
        images: Vec::new(),
        widgets: Vec::new(),
        links: Vec::new(),
        offset,
        scroll_limit: Point::default(),
    };
    let x = area.x - offset.x;
    canvas.push_clip(area);
    for line in &layout.lines {
        let y = area.y + line.y - offset.y;
        if selection.is_some()
            || matches!(
                node.kind,
                crate::NodeKind::Input | crate::NodeKind::TextArea
            )
        {
            painted.lines.push(InputLine {
                y: y + line.height / 2.0,
                positions: line
                    .stops
                    .iter()
                    .map(|(offset, left)| (*offset, x + left))
                    .collect(),
            });
        }
        if y + line.height < area.y || y >= area.y + area.height {
            continue;
        }
        for piece in &line.pieces {
            let mut rect = Rect::new(
                x + piece.x,
                y + line.height - piece.size.height,
                piece.size.width,
                piece.size.height,
            );
            let selected =
                selection.filter(|range| range.start < piece.end && range.end > piece.start);
            match piece.content {
                Content::Text { value, style, href } => {
                    rect.y =
                        (rect.y + style.shift).clamp(y, (y + line.height - rect.height).max(y));
                    if node.kind == crate::NodeKind::Text
                        && node.action != 0
                        && let Some(href) = href
                    {
                        painted
                            .links
                            .push((rect.intersection(area), piece.start, href.into()));
                    }
                    if let Some(color) = style.highlight {
                        canvas.fill(rect, color, 1.0);
                    }
                    if let Some(range) = selected {
                        let first = range.start.max(piece.start);
                        let last = range.end.min(piece.end);
                        let start = line
                            .stops
                            .iter()
                            .find(|(offset, _)| *offset == first)
                            .map_or(piece.x, |(_, x)| *x);
                        let end = line
                            .stops
                            .iter()
                            .find(|(offset, _)| *offset == last)
                            .map_or(piece.x + rect.width, |(_, x)| *x);
                        canvas.fill(
                            Rect::new(x + start, rect.y, (end - start).max(0.0), rect.height),
                            ColorRole::Selection.resolve(node.style.theme.unwrap_or_default()),
                            1.0,
                        );
                    }
                    canvas.styled_text(
                        Point::new(rect.x, rect.y),
                        value,
                        &node.style.font,
                        style.font_size,
                        style.traits,
                        style.foreground,
                    );
                    if style.underline {
                        canvas.fill(
                            Rect::new(rect.x, rect.y + rect.height - 2.0, rect.width, 1.0),
                            style.foreground,
                            0.0,
                        );
                    }
                    if style.strike {
                        canvas.fill(
                            Rect::new(rect.x, rect.y + rect.height * 0.53, rect.width, 1.0),
                            style.foreground,
                            0.0,
                        );
                    }
                }
                Content::Image(image) => {
                    if image.source.is_empty() && image.markdown_source.is_some() {
                        let tint = node.style.foreground;
                        canvas.fill(rect, tint.with_alpha(18), 4.0);
                        canvas.push_clip(rect);
                        canvas.text(
                            Point::new(rect.x + 6.0, rect.y + 4.0),
                            &image.alt,
                            &node.style.font,
                            12.0,
                            false,
                            tint,
                        );
                        canvas.pop_clip();
                    } else {
                        canvas.cropped_image(rect, &image.source, image.fit, image.crop);
                    }
                    if selected.is_some() {
                        image_outline(
                            canvas,
                            rect,
                            ColorRole::Accent.resolve(node.style.theme.unwrap_or_default()),
                        );
                    }
                    painted
                        .images
                        .push((rect.intersection(area), piece.start..piece.end));
                }
                Content::Widget(widget) => {
                    painted.widgets.push((widget.clone(), rect, piece.start))
                }
            }
        }
    }
    canvas.pop_clip();
    painted
}

fn image_outline(canvas: &mut dyn Canvas, rect: Rect, color: Color) {
    let thickness = 2.0;
    for strip in [
        Rect::new(rect.x, rect.y, rect.width, thickness),
        Rect::new(
            rect.x,
            rect.y + rect.height - thickness,
            rect.width,
            thickness,
        ),
        Rect::new(rect.x, rect.y, thickness, rect.height),
        Rect::new(
            rect.x + rect.width - thickness,
            rect.y,
            thickness,
            rect.height,
        ),
    ] {
        canvas.fill(strip, color, 0.0);
    }
}
