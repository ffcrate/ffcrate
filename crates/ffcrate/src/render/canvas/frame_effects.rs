use crate::{Canvas, Color, Edges, Rect, style::Style};

use super::paint_outline_width;

pub(super) fn paint(style: &Style, frame: Rect, radius: f32, inset: bool, canvas: &mut dyn Canvas) {
    let extra = style.utility;
    if (extra.shadow == 8) == inset {
        for &layer in extra.shadows().iter().rev() {
            let color = extra.tint_shadow(layer);
            if inset {
                let edge = frame.inset(Edges::all(-layer.spread));
                paint_outline_width(edge, color, radius, layer.blur * 0.5, canvas);
                continue;
            }
            let mut shadow = frame.inset(Edges::all(-layer.spread));
            shadow.y += layer.y;
            // Blend several nested silhouettes to approximate blur on Canvas hosts.
            // DOM hosts use the actual CSS blur and spread values.
            let passes: u16 = if layer.blur > 0.0 { 5 } else { 1 };
            for step in (0..passes).rev() {
                let expansion = layer.blur * step as f32 / passes as f32;
                let mut color = color;
                if passes > 1 {
                    color.a = ((u16::from(color.a) + passes / 2) / passes) as u8;
                }
                canvas.fill(
                    shadow.inset(Edges::all(-expansion)),
                    color,
                    (radius + layer.spread + expansion).max(0.0),
                );
            }
        }
    }
    if extra.ring_width > 0.0 && extra.ring_inset == inset {
        let color = extra.ring_color.unwrap_or(style.foreground);
        let offset = extra.ring_offset;
        let ring = extra.ring_width;
        let offset_color = extra.ring_offset_color.unwrap_or(Color::WHITE);
        if inset {
            paint_outline_width(
                frame.inset(Edges::all(offset)),
                color,
                (radius - offset).max(0.0),
                ring,
                canvas,
            );
            paint_outline_width(frame, offset_color, radius, offset, canvas);
        } else {
            let outer = ring + offset;
            paint_outline_width(
                frame.inset(Edges::all(-outer)),
                color,
                radius + outer,
                ring,
                canvas,
            );
            paint_outline_width(
                frame.inset(Edges::all(-offset)),
                offset_color,
                radius + offset,
                offset,
                canvas,
            );
        }
    }
}
