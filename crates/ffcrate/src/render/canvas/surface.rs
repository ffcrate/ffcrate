use alloc::vec::Vec;

use crate::{Affine, Color, ImageCrop, ImageFit, Point, Rect, Size, layout};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FontTraits {
    pub bold: bool,
    pub italic: bool,
    pub monospace: bool,
}

/// Drawing and measurement on a target. Coordinates are logical pixels.
pub trait Canvas {
    /// Whether this host can composite a platform web surface above the canvas.
    #[cfg(feature = "webview")]
    fn embeds_web(&self) -> bool {
        false
    }
    #[cfg(feature = "webview")]
    fn web_view_ready(&self, _key: u64, _view: &crate::webview::WebView) -> bool {
        self.embeds_web()
    }
    fn fill(&mut self, rect: Rect, color: Color, radius: f32);
    fn linear_gradient(&mut self, rect: Rect, radius: f32, gradient: crate::GradientPaint<'_>) {
        crate::render::paint::gradient::paint(self, rect, radius, gradient);
    }
    /// Paint a procedural material at a resolved animation time in seconds.
    /// `instance` is stable while this animated material is visible, or zero
    /// for a static material that can share its raster between views.
    fn shade(
        &mut self,
        rect: Rect,
        radius: f32,
        material: crate::shader::Material,
        _instance: u64,
        _seconds: f32,
        opacity: f32,
    ) -> crate::shader::DrawStatus {
        crate::render::paint::shader::paint_fallback(self, rect, radius, material, opacity);
        crate::shader::DrawStatus::Unavailable
    }
    fn text(&mut self, at: Point, text: &str, font: &str, size: f32, bold: bool, color: Color);
    fn measure_text(&mut self, text: &str, font: &str, size: f32, bold: bool) -> f32;
    /// Set the base paragraph direction in a host that supports explicit bidi context.
    fn set_text_direction(&mut self, _right_to_left: bool) {}
    fn styled_text(
        &mut self,
        at: Point,
        text: &str,
        font: &str,
        size: f32,
        traits: FontTraits,
        color: Color,
    ) {
        self.text(at, text, font, size, traits.bold, color);
    }
    fn measure_styled_text(
        &mut self,
        text: &str,
        font: &str,
        size: f32,
        traits: FontTraits,
    ) -> f32 {
        self.measure_text(text, font, size, traits.bold)
    }
    /// Draw one icon centered in its frame. Platforms can center using the outline's ink bounds.
    fn glyph(&mut self, frame: Rect, code: char, font: &str, size: f32, color: Color) {
        let mut utf8 = [0; 4];
        let text = code.encode_utf8(&mut utf8);
        let width = self.measure_text(text, font, size, false);
        let origin = Point::new(
            frame.x + (frame.width - width) / 2.0,
            frame.y + (frame.height - size) / 2.0,
        );
        self.text(origin, text, font, size, false, color);
    }
    /// Intrinsic size used to keep the same image pixels aligned during a shared transition.
    fn image_size(&mut self, _path: &str) -> Option<Size> {
        None
    }
    fn image(&mut self, rect: Rect, path: &str, fit: ImageFit);
    /// Paint straight-alpha pixels. Native hosts can override this with a bitmap blit.
    fn raster(&mut self, rect: Rect, image: &ffcrate_image::Image) {
        if !rect.visible() {
            return;
        }
        let width = image.width() as usize;
        let dx = rect.width / image.width() as f32;
        let dy = rect.height / image.height() as f32;
        for (y, row) in image.pixels().chunks_exact(width * 4).enumerate() {
            let pixels = row.as_chunks::<4>().0;
            let mut x = 0;
            while x < pixels.len() {
                let [r, g, b, a] = pixels[x];
                let run = 1 + pixels[x + 1..]
                    .iter()
                    .take_while(|pixel| **pixel == pixels[x])
                    .count();
                if a != 0 {
                    self.fill(
                        Rect::new(
                            rect.x + x as f32 * dx,
                            rect.y + y as f32 * dy,
                            run as f32 * dx,
                            dy,
                        ),
                        Color { r, g, b, a },
                        0.0,
                    );
                }
                x += run;
            }
        }
    }
    fn cropped_image(&mut self, rect: Rect, path: &str, fit: ImageFit, _crop: ImageCrop) {
        self.image(rect, path, fit);
    }
    fn image_opacity(
        &mut self,
        rect: Rect,
        path: &str,
        fit: ImageFit,
        crop: ImageCrop,
        opacity: f32,
    ) {
        if opacity > 0.0 {
            self.cropped_image(rect, path, fit, crop);
        }
    }
    fn backdrop_blur(&mut self, rect: Rect, _radius: f32, corners: f32, tint: Color) {
        self.fill(rect, tint, corners);
    }
    /// Apply a sampled backdrop blur whose strength fades to zero toward the bottom.
    fn backdrop_blur_fade(&mut self, _rect: Rect, _radius: f32, _corners: f32) {}
    fn push_clip(&mut self, rect: Rect);
    fn push_rounded_clip(&mut self, rect: Rect, _radius: f32) {
        self.push_clip(rect);
    }
    /// Apply a temporary scale for a stretch overscroll effect.
    /// Hosts without this transform can leave both methods at their defaults.
    fn push_scale(&mut self, _anchor: Point, _x: f32, _y: f32) {}
    fn pop_scale(&mut self) {}
    /// Concatenate a transform for a subtree and return whether it was applied.
    /// Canvases with the default implementation receive the transformed bounds.
    fn push_transform(&mut self, _transform: Affine) -> bool {
        false
    }
    fn pop_transform(&mut self) {}
    fn ellipse(&mut self, rect: Rect, color: Color) {
        self.fill(rect, color, rect.width.min(rect.height) / 2.0);
    }
    /// Fill a closed polygon with the even-odd rule. Small device renderers may
    /// use the scanline fallback. Desktop hosts can draw a single native path.
    fn fill_polygon(&mut self, points: &[Point], color: Color) {
        if color.a == 0
            || points.len() < 3
            || points
                .iter()
                .any(|point| !point.y.is_finite() || !point.x.is_finite())
        {
            return;
        }
        let (top, bottom) = points
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(top, bottom), p| {
                (top.min(p.y), bottom.max(p.y))
            });
        let count = layout::round_up(bottom - top).clamp(1, 1024);
        let height = (bottom - top) / count as f32;
        let mut intersections = Vec::new();
        for row in 0..count {
            intersections.clear();
            let y = top + height * row as f32;
            let sample = y + height / 2.0;
            for (&from, &to) in points.iter().zip(points.iter().cycle().skip(1)) {
                if (from.y > sample) != (to.y > sample) {
                    let fraction = (sample - from.y) / (to.y - from.y);
                    intersections.push(from.x + (to.x - from.x) * fraction);
                }
            }
            intersections.sort_unstable_by(f32::total_cmp);
            for pair in intersections.chunks_exact(2) {
                self.fill(Rect::new(pair[0], y, pair[1] - pair[0], height), color, 0.0);
            }
        }
    }
    /// Stroke a connected path with rounded ends. Desktop targets supply a
    /// continuous path renderer and simpler canvases can use the fallback.
    fn stroke_path(&mut self, points: &[Point], width: f32, color: Color) {
        if width <= 0.0 || !width.is_finite() {
            return;
        }
        let radius = width / 2.0;
        for segment in points.windows(2) {
            let (from, to) = (segment[0], segment[1]);
            let steps = layout::round_up(to.distance(from) / (width * 0.35).max(0.5)).clamp(1, 256);
            for step in 0..=steps {
                let t = step as f32 / steps as f32;
                let x = from.x + (to.x - from.x) * t;
                let y = from.y + (to.y - from.y) * t;
                self.ellipse(Rect::new(x - radius, y - radius, width, width), color);
            }
        }
    }
    fn pop_clip(&mut self);
}
