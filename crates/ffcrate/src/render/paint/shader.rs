use crate::{
    Canvas, Color, GradientPaint, GradientStop, Point, Rect,
    shader::{Effect, Material},
};

pub(crate) fn fallback_stops(material: Material) -> [GradientStop; 3] {
    let color = |rgba: [f32; 4]| {
        let [r, g, b, a] = rgba.map(|channel| (channel.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
        Color::rgba(r, g, b, a)
    };
    let primary = color(material.primary);
    let mut secondary = color(material.secondary);
    if material.effect == Effect::Sheen {
        secondary.a = (f32::from(secondary.a) * material.strength.clamp(0.0, 2.0)) as u8;
    }
    [
        GradientStop::new(0.0, primary),
        GradientStop::new(0.45, primary.mix(secondary, 0.32)),
        GradientStop::new(1.0, secondary),
    ]
}

pub(crate) fn paint_fallback(
    canvas: &mut (impl Canvas + ?Sized),
    area: Rect,
    radius: f32,
    material: Material,
    opacity: f32,
) {
    if material.effect == Effect::Dust {
        // Dust emitters can supply static specks in their vector content.
        return;
    }
    if material.effect == Effect::Glow {
        paint_glow(canvas, area, material, opacity);
        return;
    }
    let stops = fallback_stops(material);
    canvas.linear_gradient(
        area,
        radius,
        GradientPaint {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 1.0),
            stops: &stops,
            opacity,
        },
    );
}

fn paint_glow(canvas: &mut (impl Canvas + ?Sized), area: Rect, material: Material, opacity: f32) {
    let center = Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0);
    let [r, g, b, alpha] = material.primary;
    let color = Color::rgb(
        (r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        (g.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        (b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
    );
    let peak = (alpha * material.strength * opacity).clamp(0.0, 1.0);
    let mut painted: f32 = 0.0;
    for band in (1..=28).rev() {
        let radius = band as f32 / 28.0;
        let falloff = 1.0 - radius * radius;
        let alpha = peak * falloff * falloff * falloff * falloff;
        let increment = ((alpha - painted) / (1.0 - painted).max(0.001) * 255.0 + 0.5) as u8;
        if increment != 0 {
            let width = area.width * radius;
            let height = area.height * radius;
            canvas.ellipse(
                Rect::new(
                    center.x - width / 2.0,
                    center.y - height / 2.0,
                    width,
                    height,
                ),
                color.with_alpha(increment),
            );
            painted += (1.0 - painted) * f32::from(increment) / 255.0;
        }
    }
}
