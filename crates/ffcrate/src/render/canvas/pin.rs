use alloc::{vec, vec::Vec};

use crate::{Canvas, ColorRole, Node, Point, Rect, widgets::forms::pin::PIN_GAP};

use super::{Edit, InputLine};

pub(super) fn paint(
    node: &Node,
    area: Rect,
    edit: &Edit,
    focused: bool,
    (length, masked): (u8, bool),
    canvas: &mut dyn Canvas,
) -> Vec<InputLine> {
    let theme = node.style.theme.unwrap_or_default();
    let count = usize::from(length);
    let gap = PIN_GAP.min(area.width / (2.0 * count as f32));
    let width = (area.width - (count - 1) as f32 * gap) / count as f32;
    let step = width + gap;
    let selected = edit.selection();
    let caret = edit.caret.min(count - 1);
    let outline = ColorRole::Border.resolve(theme);
    let focus = ColorRole::Focus.resolve(theme);
    let field = ColorRole::Field.resolve(theme);
    let accent = ColorRole::Selection.resolve(theme);
    let text = ColorRole::Text.resolve(theme);
    let mut digits = edit.text.chars();
    let mut positions = Vec::with_capacity(edit.text.len() + 1);
    for index in 0..count {
        let x = area.x + index as f32 * step;
        let cell = Rect::new(x, area.y, width, area.height);
        let active = focused && index == caret;
        let padding = if active { 2.0 } else { 1.0 };
        canvas.fill(cell, if active { focus } else { outline }, 8.0);
        canvas.fill(
            cell.inset(crate::Edges::all(padding)),
            if focused && selected.contains(&index) {
                accent
            } else {
                field
            },
            8.0 - padding,
        );
        if index <= edit.text.len() {
            positions.push((index, x + width * 0.25));
        }
        if let Some(digit) = digits.next() {
            if masked {
                canvas.ellipse(
                    Rect::new(
                        x + width / 2.0 - 4.0,
                        area.y + area.height / 2.0 - 4.0,
                        8.0,
                        8.0,
                    ),
                    text,
                );
            } else {
                let mut buffer = [0; 4];
                let digit = digit.encode_utf8(&mut buffer);
                let size = node.style.font_size;
                let label_width = canvas.measure_text(digit, &node.style.font, size, true);
                canvas.text(
                    Point::new(
                        x + (width - label_width) / 2.0,
                        area.y + (area.height - crate::layout::line_height(node)) / 2.0,
                    ),
                    digit,
                    &node.style.font,
                    size,
                    true,
                    text,
                );
            }
        }
    }
    if edit.text.len() == count {
        positions.push((count, area.x + area.width));
    }
    vec![InputLine {
        y: area.y,
        positions,
    }]
}
