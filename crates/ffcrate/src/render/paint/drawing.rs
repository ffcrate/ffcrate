#[cfg(not(target_has_atomic = "ptr"))]
use alloc::rc::Rc as Shared;
#[cfg(target_has_atomic = "ptr")]
use alloc::sync::Arc as Shared;
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt::Write;

use crate::{Canvas, Color, Node, Point, Rect, Size};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAnchor {
    #[default]
    Start,
    Middle,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub width: f32,
}

impl Stroke {
    pub const fn new(color: Color, width: f32) -> Self {
        Self { color, width }
    }
}

/// Geometry in the drawing's logical coordinate system. Text is anchored vertically
/// at its midpoint. A filled path closes automatically.
#[derive(Clone, Debug, PartialEq)]
pub enum Graphic {
    Rect {
        bounds: Rect,
        radius: f32,
        fill: Color,
    },
    Ellipse {
        bounds: Rect,
        fill: Color,
    },
    Path {
        points: Vec<Point>,
        fill: Option<Color>,
        stroke: Option<Stroke>,
        closed: bool,
    },
    Raster {
        bounds: Rect,
        image: Shared<ffcrate_image::Image>,
        png: Shared<str>,
    },
    Text {
        at: Point,
        content: String,
        size: f32,
        fill: Color,
        anchor: TextAnchor,
        bold: bool,
    },
}

impl Graphic {
    pub fn raster(bounds: Rect, image: ffcrate_image::Image) -> Self {
        let png = png_uri(&image.encode_png()).into();
        Self::Raster {
            bounds,
            image: Shared::new(image),
            png,
        }
    }

    pub fn line(points: impl IntoIterator<Item = Point>, stroke: Stroke) -> Self {
        Self::Path {
            points: points.into_iter().collect(),
            fill: None,
            stroke: Some(stroke),
            closed: false,
        }
    }

    pub fn polygon(
        points: impl IntoIterator<Item = Point>,
        fill: Color,
        stroke: Option<Stroke>,
    ) -> Self {
        Self::Path {
            points: points.into_iter().collect(),
            fill: Some(fill),
            stroke,
            closed: true,
        }
    }

    fn valid(&self) -> bool {
        let point = |p: Point| p.x.is_finite() && p.y.is_finite();
        let size = |v: f32| v.is_finite() && v > 0.0;
        let rect = |r: Rect| point(Point::new(r.x, r.y)) && size(r.width) && size(r.height);
        match self {
            Self::Rect { bounds, radius, .. } => rect(*bounds) && radius.is_finite(),
            Self::Ellipse { bounds, .. } => rect(*bounds),
            Self::Raster { bounds, .. } => rect(*bounds),
            Self::Path {
                points,
                stroke,
                fill,
                ..
            } => {
                points.len() >= if fill.is_some() { 3 } else { 2 }
                    && points.iter().copied().all(point)
                    && stroke.is_none_or(|s| size(s.width))
            }
            Self::Text {
                at,
                size: font,
                content,
                ..
            } => point(*at) && size(*font) && !content.is_empty(),
        }
    }

    pub(crate) fn svg(&self) -> (&'static str, BTreeMap<&'static str, String>, &str) {
        match self {
            Self::Raster { bounds, png, .. } => (
                "image",
                BTreeMap::from([
                    ("x", bounds.x.to_string()),
                    ("y", bounds.y.to_string()),
                    ("width", bounds.width.to_string()),
                    ("height", bounds.height.to_string()),
                    ("preserveAspectRatio", "none".into()),
                    ("href", png.to_string()),
                ]),
                "",
            ),
            Self::Rect {
                bounds,
                radius,
                fill,
            } => (
                "rect",
                BTreeMap::from([
                    ("x", bounds.x.to_string()),
                    ("y", bounds.y.to_string()),
                    ("width", bounds.width.to_string()),
                    ("height", bounds.height.to_string()),
                    ("rx", radius.max(0.0).to_string()),
                    ("fill", hex(*fill)),
                ]),
                "",
            ),
            Self::Ellipse { bounds, fill } => (
                "ellipse",
                BTreeMap::from([
                    ("cx", (bounds.x + bounds.width / 2.0).to_string()),
                    ("cy", (bounds.y + bounds.height / 2.0).to_string()),
                    ("rx", (bounds.width / 2.0).to_string()),
                    ("ry", (bounds.height / 2.0).to_string()),
                    ("fill", hex(*fill)),
                ]),
                "",
            ),
            Self::Path {
                points,
                fill,
                stroke,
                closed,
            } => {
                let mut data = String::new();
                for (index, point) in points.iter().enumerate() {
                    let command = if index == 0 { 'M' } else { 'L' };
                    write!(data, "{command}{} {}", point.x, point.y).unwrap();
                }
                if *closed || fill.is_some() {
                    data.push('Z');
                }
                let mut attrs = BTreeMap::from([
                    ("d", data),
                    ("fill", fill.map_or_else(|| "none".into(), hex)),
                    ("fill-rule", "evenodd".into()),
                ]);
                if let Some(stroke) = stroke {
                    attrs.extend([
                        ("stroke", hex(stroke.color)),
                        ("stroke-width", stroke.width.to_string()),
                        ("stroke-linejoin", "round".into()),
                        ("stroke-linecap", "round".into()),
                    ]);
                }
                ("path", attrs, "")
            }
            Self::Text {
                at,
                content,
                size,
                fill,
                anchor,
                bold,
            } => (
                "text",
                BTreeMap::from([
                    ("x", at.x.to_string()),
                    ("y", at.y.to_string()),
                    ("font-size", size.to_string()),
                    ("fill", hex(*fill)),
                    (
                        "text-anchor",
                        match anchor {
                            TextAnchor::Start => "start",
                            TextAnchor::Middle => "middle",
                            TextAnchor::End => "end",
                        }
                        .into(),
                    ),
                    ("dominant-baseline", "central".into()),
                    ("font-family", "system-ui,sans-serif".into()),
                    ("font-weight", if *bold { "600" } else { "400" }.into()),
                ]),
                content,
            ),
        }
    }
}

/// Retained vector geometry shared by Canvas, SVG projection and SVG export.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    pub(crate) size: Size,
    pub(crate) shapes: Shared<Vec<Graphic>>,
}

impl Drawing {
    pub fn new(size: Size, graphics: impl IntoIterator<Item = Graphic>) -> Self {
        let extent = |value: f32| {
            if value.is_finite() {
                value.max(1.0)
            } else {
                1.0
            }
        };
        Self {
            size: Size::new(extent(size.width), extent(size.height)),
            shapes: Shared::new(graphics.into_iter().filter(Graphic::valid).collect()),
        }
    }

    pub fn size(&self) -> Size {
        self.size
    }
    pub fn graphics(&self) -> &[Graphic] {
        &self.shapes
    }

    pub(crate) fn view_box(&self) -> String {
        format!("0 0 {} {}", self.size.width, self.size.height)
    }

    pub fn to_svg(&self, title: &str) -> String {
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"{}\" role=\"img\"><title>",
            self.size.width,
            self.size.height,
            self.view_box(),
        );
        escape(&mut svg, title);
        svg.push_str("</title>");
        for graphic in self.graphics() {
            let (tag, attributes, text) = graphic.svg();
            write!(svg, "<{tag}").unwrap();
            for (attribute, value) in attributes {
                write!(svg, " {attribute}=\"").unwrap();
                escape(&mut svg, &value);
                svg.push('"');
            }
            if text.is_empty() {
                svg.push_str("/>");
            } else {
                svg.push('>');
                escape(&mut svg, text);
                write!(svg, "</{tag}>").unwrap();
            }
        }
        svg.push_str("</svg>");
        svg
    }

    pub(crate) fn viewport(&self, rect: Rect) -> DrawingViewport {
        let scale = (rect.width / self.size.width)
            .min(rect.height / self.size.height)
            .max(f32::MIN_POSITIVE);
        DrawingViewport {
            origin: Point::new(
                rect.x + (rect.width - self.size.width * scale) / 2.0,
                rect.y + (rect.height - self.size.height * scale) / 2.0,
            ),
            scale,
        }
    }

    pub(crate) fn paint(&self, canvas: &mut dyn Canvas, rect: Rect) {
        let viewport = self.viewport(rect);
        let mut path = Vec::new();
        for graphic in self.graphics() {
            match graphic {
                Graphic::Rect {
                    bounds,
                    radius,
                    fill,
                } => {
                    canvas.fill(
                        viewport.rect(*bounds),
                        *fill,
                        viewport.scale * radius.max(0.0),
                    );
                }
                Graphic::Ellipse { bounds, fill } => canvas.ellipse(viewport.rect(*bounds), *fill),
                Graphic::Raster { bounds, image, .. } => {
                    canvas.raster(viewport.rect(*bounds), image)
                }
                Graphic::Path {
                    points,
                    fill,
                    stroke,
                    closed,
                } => {
                    path.clear();
                    path.extend(points.iter().map(|p| viewport.point(*p)));
                    if let Some(fill) = fill {
                        canvas.fill_polygon(&path, *fill);
                    }
                    if let Some(stroke) = stroke {
                        if *closed || fill.is_some() {
                            path.push(path[0]);
                        }
                        canvas.stroke_path(&path, stroke.width * viewport.scale, stroke.color);
                    }
                }
                Graphic::Text {
                    at,
                    content,
                    size,
                    fill,
                    anchor,
                    bold,
                } => {
                    let point = viewport.point(*at);
                    let size = size * viewport.scale;
                    let factor = match anchor {
                        TextAnchor::Start => 0.,
                        TextAnchor::Middle => 0.5,
                        TextAnchor::End => 1.,
                    };
                    let offset = if factor > 0.0 {
                        canvas.measure_text(content, "", size, *bold) * factor
                    } else {
                        0.0
                    };
                    canvas.text(
                        Point::new(point.x - offset, point.y - size * 0.62),
                        content,
                        "",
                        size,
                        *bold,
                        *fill,
                    );
                }
            }
        }
    }
}

fn png_uri(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity(22 + bytes.len().div_ceil(3) * 4);
    output.push_str("data:image/png;base64,");
    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        for (index, digit) in [
            first >> 2,
            ((first & 3) << 4) + (second >> 4),
            ((second & 15) << 2) + (third >> 6),
            third & 63,
        ]
        .into_iter()
        .enumerate()
        {
            output.push(if index <= chunk.len() {
                DIGITS[usize::from(digit)] as char
            } else {
                '='
            });
        }
    }
    output
}

impl From<Drawing> for Node {
    fn from(drawing: Drawing) -> Self {
        Self::drawing(drawing)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct DrawingViewport {
    origin: Point,
    scale: f32,
}

impl DrawingViewport {
    fn point(self, value: Point) -> Point {
        Point::new(
            self.origin.x + value.x * self.scale,
            self.origin.y + value.y * self.scale,
        )
    }

    fn rect(self, value: Rect) -> Rect {
        let origin = self.point(Point::new(value.x, value.y));
        Rect::new(
            origin.x,
            origin.y,
            value.width * self.scale,
            value.height * self.scale,
        )
    }

    pub(crate) fn local(self, value: Point) -> Point {
        Point::new(
            (value.x - self.origin.x) / self.scale,
            (value.y - self.origin.y) / self.scale,
        )
    }
}

fn hex(color: Color) -> String {
    format!(
        "#{:02x}{:02x}{:02x}{:02x}",
        color.r, color.g, color.b, color.a
    )
}

fn escape(out: &mut String, value: &str) {
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\u{0}'..='\u{8}' | '\u{b}'..='\u{c}' | '\u{e}'..='\u{1f}' => {}
            ch => out.push(ch),
        }
    }
}
