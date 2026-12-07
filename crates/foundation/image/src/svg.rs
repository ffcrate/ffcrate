//! In-memory SVG rasterization for first-party assets.
pub mod path;

use alloc::{borrow::ToOwned, collections::BTreeMap, format, string::String, vec, vec::Vec};
use core::{f64::consts::TAU, ops::Range};

use crate::Image;
use path::{Numbers, Path, Point};

struct Surface {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 4]>,
}

impl Surface {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![[0; 4]; width * height],
        }
    }

    fn paint(&mut self, mask: &[bool], color: [u8; 4]) {
        for (pixel, &covered) in self.pixels.iter_mut().zip(mask) {
            if covered {
                blend_pixel(pixel, color);
            }
        }
    }
}

fn blend_pixel(pixel: &mut [u8; 4], color: [u8; 4]) {
    let a = u32::from(color[3]);
    let back = u32::from(pixel[3]) * (255 - a) / 255;
    let total = a + back;
    if total != 0 {
        for i in 0..3 {
            pixel[i] = ((u32::from(color[i]) * a + u32::from(pixel[i]) * back) / total) as u8;
        }
    }
    pixel[3] = total as u8;
}

fn blend_group(pixel: &mut [u8; 4], color: [u8; 4], mode: Option<&str>) {
    let Some(mode) = mode else {
        blend_pixel(pixel, color);
        return;
    };
    if color[3] == 0 {
        return;
    }
    if pixel[3] == 0 {
        *pixel = color;
        return;
    }
    let source_alpha = f64::from(color[3]) / 255.0;
    let back_alpha = f64::from(pixel[3]) / 255.0;
    let alpha = source_alpha + back_alpha * (1.0 - source_alpha);
    for channel in 0..3 {
        let source = f64::from(color[channel]) / 255.0;
        let back = f64::from(pixel[channel]) / 255.0;
        let hard_light = |a, b| {
            if a <= 0.5 {
                2.0 * a * b
            } else {
                1.0 - 2.0 * (1.0 - a) * (1.0 - b)
            }
        };
        let mixed = match mode {
            "multiply" => source * back,
            "screen" => source + back - source * back,
            "overlay" => hard_light(back, source),
            "darken" => source.min(back),
            "lighten" => source.max(back),
            "color-dodge" if back == 0.0 => 0.0,
            "color-dodge" => (back / (1.0 - source)).min(1.0),
            "color-burn" if back == 1.0 => 1.0,
            "color-burn" => 1.0 - ((1.0 - back) / source).min(1.0),
            "hard-light" => hard_light(source, back),
            "soft-light" if source <= 0.5 => back - (1.0 - 2.0 * source) * back * (1.0 - back),
            "soft-light" => {
                let effect = if back <= 0.25 {
                    ((16.0 * back - 12.0) * back + 4.0) * back
                } else {
                    back.sqrt()
                };
                back + (2.0 * source - 1.0) * (effect - back)
            }
            "difference" => (back - source).abs(),
            "exclusion" => back + source - 2.0 * back * source,
            _ => source,
        };
        let value = source_alpha * ((1.0 - back_alpha) * source + back_alpha * mixed)
            + back_alpha * (1.0 - source_alpha) * back;
        pixel[channel] = (value / alpha * 255.0).round() as u8;
    }
    pixel[3] = (alpha * 255.0).round() as u8;
}

#[derive(Default)]
struct Element {
    name: String,
    attributes: BTreeMap<String, String>,
    children: Vec<Element>,
}
impl Element {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attributes.get(key).map(String::as_str)
    }
    fn attribute(&self, key: &str) -> Option<&str> {
        self.attr("style")
            .and_then(|style| {
                style
                    .split(';')
                    .filter_map(|pair| pair.split_once(':'))
                    .rfind(|(name, _)| name.trim() == key)
                    .map(|(_, value)| value.trim())
            })
            .or_else(|| self.attr(key))
    }
}

pub fn normalize(source: &str) -> Result<String, String> {
    let source = source.trim_start_matches('\u{feff}').trim();
    let mut xml = Xml::new(source);
    let (root, start) = xml.document()?;
    if root.name != "svg" {
        return Err("expected an SVG document".into());
    }
    let mut repaired = String::new();
    let tail = &source[start + 1..];
    let name_len = tail
        .find(|c: char| c.is_whitespace() || matches!(c, '>' | '/'))
        .unwrap_or(tail.len());
    let namespace = tail[..name_len]
        .rsplit_once(':')
        .map(|(prefix, _)| format!("xmlns:{prefix}"))
        .unwrap_or_else(|| "xmlns".into());
    if root.attr(&namespace.to_ascii_lowercase()).is_none() {
        repaired.push_str(&format!(" {namespace}=\"http://www.w3.org/2000/svg\""));
    }
    let bounds = viewbox(&root)?;
    if root.attr("viewbox").is_none() {
        repaired.push_str(&format!(" viewBox=\"0 0 {} {}\"", bounds[2], bounds[3]));
    }
    if root.attr("width").is_none() {
        repaired.push_str(&format!(" width=\"{}\"", bounds[2]));
    }
    if root.attr("height").is_none() {
        repaired.push_str(&format!(" height=\"{}\"", bounds[3]));
    }
    let mut result = source.to_owned();
    result.insert_str(start + 1 + name_len, &repaired);
    if let Some(doctype) = xml.doctype {
        result.replace_range(doctype, "");
    }
    Ok(result)
}

struct Xml<'a> {
    source: &'a str,
    at: usize,
    doctype: Option<Range<usize>>,
}
impl<'a> Xml<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            at: 0,
            doctype: None,
        }
    }
    fn rest(&self) -> &'a str {
        &self.source[self.at..]
    }
    fn space(&mut self) {
        self.at += self.rest().len() - self.rest().trim_start().len();
    }
    fn document(&mut self) -> Result<(Element, usize), String> {
        self.space();
        if self.rest().starts_with("<?xml ") {
            self.until("?>")?;
        }
        self.comments()?;
        if let Some(header) = self.rest().strip_prefix("<!DOCTYPE ") {
            let (header, _) = header.split_once('>').ok_or("unterminated SVG DOCTYPE")?;
            if header.contains(['[', '<']) || header.split_whitespace().next() != Some("svg") {
                return Err(
                    "SVG DOCTYPE may only name the root and cannot declare entities".into(),
                );
            }
            let start = self.at;
            self.until(">")?;
            self.doctype = Some(start..self.at);
            self.comments()?;
        }
        let start = self.at;
        let root = self.element(0)?;
        self.comments()?;
        if !self.rest().is_empty() {
            return Err("unexpected data after SVG root".into());
        }
        Ok((root, start))
    }
    fn until(&mut self, end: &str) -> Result<(), String> {
        let n = self.rest().find(end).ok_or("unterminated SVG markup")?;
        self.at += n + end.len();
        Ok(())
    }
    fn comments(&mut self) -> Result<(), String> {
        self.space();
        while self.rest().starts_with("<!--") {
            self.until("-->")?;
            self.space();
        }
        Ok(())
    }
    fn name(&mut self) -> Result<&'a str, String> {
        let rest = self.rest();
        let end = rest
            .bytes()
            .take_while(|n| n.is_ascii_alphanumeric() || matches!(n, b':' | b'-' | b'_' | b'.'))
            .count();
        if end == 0 {
            return Err("invalid SVG XML name".into());
        }
        self.at += end;
        Ok(&rest[..end])
    }
    fn element(&mut self, depth: usize) -> Result<Element, String> {
        if depth >= 64 || !self.rest().starts_with('<') {
            return Err("invalid or excessively nested SVG XML".into());
        }
        self.at += 1;
        let full = self.name()?;
        let name = full.rsplit(':').next().unwrap().to_ascii_lowercase();
        if matches!(
            name.as_str(),
            "script"
                | "foreignobject"
                | "iframe"
                | "a"
                | "set"
                | "animate"
                | "animatetransform"
                | "animatemotion"
        ) {
            return Err(format!("SVG <{name}> must be flattened into a static icon"));
        }
        let mut tag = Element {
            name,
            ..Default::default()
        };
        loop {
            self.space();
            if self.rest().starts_with("/>") {
                self.at += 2;
                return Ok(tag);
            }
            if self.rest().starts_with('>') {
                self.at += 1;
                break;
            }
            let name = self.name()?.to_ascii_lowercase();
            self.space();
            if !self.rest().starts_with('=') {
                return Err("missing SVG attribute value".into());
            }
            self.at += 1;
            self.space();
            let quote = self
                .rest()
                .chars()
                .next()
                .filter(|c| matches!(c, '\'' | '"'))
                .ok_or("quote SVG attribute values")?;
            self.at += 1;
            let end = self
                .rest()
                .find(quote)
                .ok_or("unterminated SVG attribute")?;
            let value = entities(&self.rest()[..end])?;
            self.at += end + 1;
            if name.starts_with("on") || name == "xml:base" {
                return Err("SVG event attributes and external base URLs are unsupported".into());
            }
            if matches!(name.as_str(), "href" | "xlink:href")
                && !value.trim().starts_with('#')
                && !(tag.name == "image"
                    && [
                        "data:image/png;base64,",
                        "data:image/jpeg;base64,",
                        "data:image/gif;base64,",
                        "data:image/webp;base64,",
                    ]
                    .iter()
                    .any(|format| value.trim().starts_with(format)))
            {
                return Err("embed image data or use an internal SVG reference".into());
            }
            static_css(&value)?;
            tag.attributes.insert(name, value);
        }
        loop {
            self.comments()?;
            if self.rest().starts_with("</") {
                self.at += 2;
                let close = self.name()?;
                self.space();
                if close != full || !self.rest().starts_with('>') {
                    return Err(format!("mismatched SVG closing tag for <{full}>"));
                }
                self.at += 1;
                return Ok(tag);
            }
            if self.rest().starts_with("<![CDATA[") {
                let raw = self.rest().strip_prefix("<![CDATA[").unwrap();
                let at = raw.find("]]>").ok_or("unterminated CDATA")?;
                if tag.name == "style" {
                    static_css(&raw[..at])?;
                }
                self.at += 9 + at + 3;
            } else if self.rest().starts_with('<') {
                tag.children.push(self.element(depth + 1)?);
            } else {
                let end = self.rest().find('<').ok_or("unclosed SVG element")?;
                if tag.name == "style" {
                    static_css(&entities(&self.rest()[..end])?)?;
                }
                self.at += end;
            }
        }
    }
}

fn static_css(value: &str) -> Result<(), String> {
    let lower = value.to_ascii_lowercase();
    if lower.contains("@import") || lower.contains("javascript:") || lower.contains('\\') {
        return Err("SVG must use local, static styles".into());
    }
    for target in lower.split("url(").skip(1) {
        if !target
            .trim_start()
            .trim_start_matches(['\'', '"'])
            .starts_with('#')
        {
            return Err("SVG paint URLs must reference an internal ID".into());
        }
    }
    Ok(())
}

fn entities(text: &str) -> Result<String, String> {
    if !text.contains('&') {
        return Ok(text.to_owned());
    }
    let mut result = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        result.push_str(before);
        let (name, next) = after.split_once(';').ok_or("unterminated SVG XML entity")?;
        let char = match name {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            _ => char::from_u32(
                if let Some(hex) = name.strip_prefix("#x") {
                    u32::from_str_radix(hex, 16)
                } else if let Some(decimal) = name.strip_prefix('#') {
                    decimal.parse()
                } else {
                    return Err("external XML entities are unsupported".into());
                }
                .map_err(|_| "invalid SVG numeric XML entity")?,
            )
            .ok_or("invalid SVG char")?,
        };
        result.push(char);
        rest = next;
    }
    result.push_str(rest);
    Ok(result)
}

fn viewbox(root: &Element) -> Result<[f64; 4], String> {
    if let Some(value) = root.attr("viewbox") {
        let values = Numbers::new(value).all()?;
        if let [x, y, w, h] = values.as_slice()
            && *w > 0.0
            && *h > 0.0
        {
            return Ok([*x, *y, *w, *h]);
        }
        return Err("viewBox needs a positive width and height".into());
    }
    let dimension = |key, fallback| match root
        .attr(key)
        .and_then(|value| value.trim().strip_suffix('%'))
    {
        Some(percent) => length(Some(percent), 100.0).map(|percent| percent * fallback / 100.0),
        None => length(root.attr(key), fallback),
    };
    let width = dimension("width", 24.0)?;
    let height = dimension("height", width)?;
    if width <= 0.0 || height <= 0.0 {
        return Err("SVG canvas needs positive dimensions".into());
    }
    Ok([0.0, 0.0, width, height])
}

fn length(value: Option<&str>, fallback: f64) -> Result<f64, String> {
    let Some(value) = value else {
        return Ok(fallback);
    };
    let raw = value.trim();
    let (value_in_units, px_per_unit) = [
        ("px", 1.0),
        ("mm", 96.0 / 25.4),
        ("cm", 96.0 / 2.54),
        ("in", 96.0),
        ("pt", 96.0 / 72.0),
        ("pc", 16.0),
        ("em", 16.0),
        ("ex", 8.0),
    ]
    .into_iter()
    .find_map(|(unit, scale)| raw.strip_suffix(unit).map(|n| (n, scale)))
    .unwrap_or((raw, 1.0));
    value_in_units
        .parse::<f64>()
        .ok()
        .map(|n| n * px_per_unit)
        .filter(|n| n.is_finite() && n.abs() <= 1_000_000.0)
        .ok_or_else(|| format!("flatten SVG length {value:?} to pixels"))
}

#[derive(Clone, Copy)]
struct Matrix([f64; 6]);
impl Matrix {
    const ID: Self = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    fn point(self, p: Point) -> Point {
        let [a, b, c, d, e, f] = self.0;
        (a * p.0 + c * p.1 + e, b * p.0 + d * p.1 + f)
    }
    fn inverse(self) -> Option<Self> {
        let [a, b, c, d, x, y] = self.0;
        let det = a * d - b * c;
        (det.is_finite() && det != 0.0).then(|| {
            Self([
                d / det,
                -b / det,
                -c / det,
                a / det,
                (c * y - d * x) / det,
                (b * x - a * y) / det,
            ])
        })
    }

    fn times(self, other: Self) -> Self {
        let [a, b, c, d, e, f] = self.0;
        let [u, v, w, x, y, z] = other.0;
        Self([
            a * u + c * v,
            b * u + d * v,
            a * w + c * x,
            b * w + d * x,
            a * y + c * z + e,
            b * y + d * z + f,
        ])
    }
    fn move_by(x: f64, y: f64) -> Self {
        Self([1.0, 0.0, 0.0, 1.0, x, y])
    }
    fn read(value: Option<&str>) -> Result<Self, String> {
        let mut total = Self::ID;
        let mut list = value.unwrap_or("");
        while !list.trim_matches([',', ' ', '\t', '\n', '\r']).is_empty() {
            let (name, tail) = list.split_once('(').ok_or("invalid SVG transform")?;
            let (args, next) = tail.split_once(')').ok_or("invalid SVG transform")?;
            list = next;
            let vals = Numbers::new(args).all()?;
            let next = match (
                name.trim_matches([',', ' ', '\t', '\n', '\r']),
                vals.as_slice(),
            ) {
                ("matrix", [a, b, c, d, e, f]) => Self([*a, *b, *c, *d, *e, *f]),
                ("translate", [x]) => Self::move_by(*x, 0.0),
                ("translate", [x, y]) => Self::move_by(*x, *y),
                ("scale", [x]) => Self([*x, 0.0, 0.0, *x, 0.0, 0.0]),
                ("scale", [x, y]) => Self([*x, 0.0, 0.0, *y, 0.0, 0.0]),
                ("rotate", [a]) | ("rotate", [a, _, _]) => {
                    let (s, c) = a.to_radians().sin_cos();
                    let rot = Self([c, s, -s, c, 0.0, 0.0]);
                    if let [_, x, y] = vals.as_slice() {
                        Self::move_by(*x, *y)
                            .times(rot)
                            .times(Self::move_by(-x, -y))
                    } else {
                        rot
                    }
                }
                ("skewX", [a]) => Self([1.0, 0.0, a.to_radians().tan(), 1.0, 0.0, 0.0]),
                ("skewY", [a]) => Self([1.0, a.to_radians().tan(), 0.0, 1.0, 0.0, 0.0]),
                _ => return Err("unsupported SVG transform".into()),
            };
            total = total.times(next);
        }
        if total.0.iter().all(|n| n.is_finite() && n.abs() < 1e14) {
            Ok(total)
        } else {
            Err("SVG transform is too large".into())
        }
    }
}

/// Rasterize the SVG into caller-sized straight-alpha RGBA pixels.
pub fn render(source: &str, width: u32, height: u32, scale_to_fit: f64) -> Result<Image, String> {
    render_with_images(source, width, height, scale_to_fit, |_| None)
}

/// Rasterize with decoded image resources supplied by the caller.
pub fn render_with_images<'image>(
    source: &str,
    width: u32,
    height: u32,
    scale_to_fit: f64,
    image: impl Fn(&str) -> Option<&'image Image>,
) -> Result<Image, String> {
    if width == 0
        || height == 0
        || width > 2048
        || height > 2048
        || !scale_to_fit.is_finite()
        || !(0.0..=1.0).contains(&scale_to_fit)
        || scale_to_fit == 0.0
        || source.len() > 12 * 1024 * 1024
    {
        return Err("invalid raster dimensions or SVG size".into());
    }
    let (width, height) = (width as usize, height as usize);
    let (root, _) = Xml::new(source).document()?;
    let [x, y, w, h] = viewbox(&root)?;
    let scale = (width as f64 / w).min(height as f64 / h) * scale_to_fit;
    let transform = Matrix([
        scale,
        0.0,
        0.0,
        scale,
        (width as f64 - w * scale) / 2.0 - x * scale,
        (height as f64 - h * scale) / 2.0 - y * scale,
    ]);
    let mut raster = Painter {
        img: Surface::new(width, height),
        ids: BTreeMap::new(),
        expand: 0,
        points: 0,
        image: &image,
    };
    fn index<'a>(root: &'a Element, ids: &mut BTreeMap<&'a str, &'a Element>) {
        if let Some(id) = root.attr("id") {
            ids.insert(id, root);
        }
        for child in &root.children {
            index(child, ids);
        }
    }
    index(&root, &mut raster.ids);
    raster.node(&root, transform, Paint::default())?;
    Image::rgba(
        width as u32,
        height as u32,
        raster.img.pixels.into_flattened(),
    )
    .map_err(|_| "invalid raster storage".into())
}

#[derive(Clone, Copy)]
enum Ink<'a> {
    Solid([u8; 4]),
    Gradient(&'a str),
}

impl<'a> Ink<'a> {
    fn parse(value: &'a str, current: [u8; 4]) -> Result<Option<Self>, String> {
        if let Some(reference) = reference(value) {
            return Ok(Some(Self::Gradient(reference)));
        }
        Ok(color(value, current)?.map(Self::Solid))
    }
}

fn reference(value: &str) -> Option<&str> {
    value.strip_prefix("url(#")?.strip_suffix(')')
}

#[derive(Clone, Copy)]
struct Paint<'a> {
    fill: Option<Ink<'a>>,
    stroke: Option<Ink<'a>>,
    color: [u8; 4],
    opacity: f64,
    fill_opacity: f64,
    stroke_opacity: f64,
    stroke_width: f64,
    even_odd: bool,
    cap: Option<&'static str>,
}
impl Default for Paint<'_> {
    fn default() -> Self {
        Self {
            fill: Some(Ink::Solid([0, 0, 0, 255])),
            stroke: None,
            color: [0, 0, 0, 255],
            opacity: 1.0,
            fill_opacity: 1.0,
            stroke_opacity: 1.0,
            stroke_width: 1.0,
            even_odd: false,
            cap: None,
        }
    }
}
impl<'a> Paint<'a> {
    fn on(mut self, el: &'a Element) -> Result<Self, String> {
        if let Some(value) = el.attribute("color")
            && let Some(color) = color(value, self.color)?
        {
            self.color = color;
        }
        if let Some(value) = el.attribute("fill") {
            self.fill = Ink::parse(value, self.color)?;
        }
        if let Some(value) = el.attribute("stroke") {
            self.stroke = Ink::parse(value, self.color)?;
        }
        if let Some(value) = el.attribute("fill-rule") {
            self.even_odd = value == "evenodd";
        }
        if let Some(value) = el.attribute("stroke-linecap") {
            self.cap = match value {
                "square" => Some("square"),
                "round" => Some("round"),
                _ => None,
            };
        }
        self.stroke_width = length(el.attribute("stroke-width"), self.stroke_width)?.max(0.0);
        self.opacity *= opacity(el.attribute("opacity"), 1.0)?;
        self.fill_opacity = opacity(el.attribute("fill-opacity"), self.fill_opacity)?;
        self.stroke_opacity = opacity(el.attribute("stroke-opacity"), self.stroke_opacity)?;
        Ok(self)
    }
}

fn opacity(value: Option<&str>, fallback: f64) -> Result<f64, String> {
    let Some(value) = value else {
        return Ok(fallback);
    };
    if let Some(raw) = value.strip_suffix('%') {
        return Ok((length(Some(raw), 100.0)? / 100.0).clamp(0.0, 1.0));
    }
    Ok(length(Some(value), fallback)?.clamp(0.0, 1.0))
}

fn color(text: &str, current: [u8; 4]) -> Result<Option<[u8; 4]>, String> {
    let text = text.trim().to_ascii_lowercase();
    if text == "none" {
        return Ok(None);
    }
    if text == "currentcolor" || text == "inherit" {
        return Ok(Some(current));
    }
    if let Some(hex) = text.strip_prefix('#') {
        let push = |digit: u8| {
            (digit as char)
                .to_digit(16)
                .map(|d| d as u8)
                .ok_or("invalid SVG hex paint")
        };
        let mut rgba = [0, 0, 0, 255];
        if matches!(hex.len(), 3 | 4) {
            for (i, b) in hex.bytes().enumerate() {
                rgba[i] = push(b)? * 17;
            }
        } else if matches!(hex.len(), 6 | 8) {
            for (i, pair) in hex.as_bytes().as_chunks::<2>().0.iter().enumerate() {
                rgba[i] = push(pair[0])? * 16 + push(pair[1])?;
            }
        } else {
            return Err("invalid hex paint length".into());
        }
        return Ok(Some(rgba));
    }
    for prefix in ["rgb(", "rgba("] {
        if let Some(raw) = text.strip_prefix(prefix).and_then(|v| v.strip_suffix(')')) {
            let parts = raw
                .split([',', ' ', '/'])
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>();
            if !matches!(parts.len(), 3 | 4) {
                return Err("invalid RGB paint".into());
            }
            let mut rgba = [0, 0, 0, 255];
            for (i, value) in parts.into_iter().enumerate() {
                rgba[i] = if i == 3 || (value.ends_with('%')) {
                    (opacity(Some(value), 1.0)? * 255.0).round() as u8
                } else {
                    length(Some(value), 0.0)?.round().clamp(0.0, 255.0) as u8
                };
            }
            return Ok(Some(rgba));
        }
    }
    Ok(Some(match text.as_str() {
        "transparent" => [0, 0, 0, 0],
        "black" => [0, 0, 0, 255],
        "white" => [255, 255, 255, 255],
        "red" => [255, 0, 0, 255],
        "yellow" => [255, 255, 0, 255],
        "blue" => [0, 0, 255, 255],
        "green" => [0, 128, 0, 255],
        "gray" | "grey" => [128, 128, 128, 255],
        "orange" => [255, 165, 0, 255],
        "navy" => [0, 0, 128, 255],
        "purple" => [128, 0, 128, 255],
        "teal" => [0, 128, 128, 255],
        _ => return Err(format!("paint {text:?} requires the full SVG renderer")),
    }))
}

struct Painter<'a, 'image> {
    img: Surface,
    ids: BTreeMap<&'a str, &'a Element>,
    expand: usize,
    points: usize,
    image: &'a dyn Fn(&str) -> Option<&'image Image>,
}

impl<'a> Painter<'a, '_> {
    fn node(&mut self, el: &'a Element, parent: Matrix, paint: Paint<'a>) -> Result<(), String> {
        if matches!(
            el.name.as_str(),
            "defs" | "desc" | "title" | "metadata" | "mask" | "clippath"
        ) || el.attribute("display") == Some("none")
            || el.attribute("visibility") == Some("hidden")
        {
            return Ok(());
        }
        for attribute in ["filter", "class"] {
            if el
                .attribute(attribute)
                .is_some_and(|v| v != "none" && !v.is_empty())
            {
                return Err(format!("{attribute} requires the full SVG renderer"));
            }
        }
        let transform = parent.times(Matrix::read(el.attribute("transform"))?);
        let mut paint = paint.on(el)?;
        let mask = el.attribute("mask").and_then(reference);
        let clip = el.attribute("clip-path").and_then(reference);
        let opacity = paint.opacity;
        let blend = el
            .attribute("mix-blend-mode")
            .filter(|value| *value != "normal");
        let grouped = opacity < 1.0 && !el.children.is_empty();
        if mask.is_some() || clip.is_some() || grouped || blend.is_some() {
            let outer = self.isolate()?;
            paint.opacity = 1.0;
            let result = self.content(el, transform, paint);
            let mut inside = core::mem::replace(&mut self.img, outer);
            self.expand -= 1;
            result?;
            for id in [mask, clip].into_iter().flatten() {
                let coverage = self.coverage(id, transform)?;
                for (pixel, alpha) in inside.pixels.iter_mut().zip(coverage) {
                    pixel[3] = (u16::from(pixel[3]) * u16::from(alpha) / 255) as u8;
                }
            }
            for (dest, mut source) in self.img.pixels.iter_mut().zip(inside.pixels) {
                source[3] = (f64::from(source[3]) * opacity) as u8;
                blend_group(dest, source, blend);
            }
            return Ok(());
        }
        self.content(el, transform, paint)
    }

    fn isolate(&mut self) -> Result<Surface, String> {
        let (width, height) = (self.img.width, self.img.height);
        if self.expand >= 24 || (self.expand + 2) * width * height > 16_777_216 {
            return Err("compositing budget exceeded".into());
        }
        self.expand += 1;
        Ok(core::mem::replace(
            &mut self.img,
            Surface::new(width, height),
        ))
    }

    fn coverage(&mut self, id: &str, transform: Matrix) -> Result<Vec<u8>, String> {
        let definition = *self.ids.get(id).ok_or("missing clipping definition")?;
        if !matches!(definition.name.as_str(), "mask" | "clippath") {
            return Err("invalid clipping definition".into());
        }
        let outer = self.isolate()?;
        let result = definition
            .children
            .iter()
            .try_for_each(|child| self.node(child, transform, Paint::default()));
        let pixels = core::mem::replace(&mut self.img, outer).pixels;
        self.expand -= 1;
        result?;
        let alpha_only =
            definition.name == "clippath" || definition.attribute("mask-type") == Some("alpha");
        Ok(pixels
            .into_iter()
            .map(|[r, g, b, a]| {
                if alpha_only {
                    return a;
                }
                let luminance = (54 * u32::from(r) + 183 * u32::from(g) + 19 * u32::from(b)) / 256;
                (luminance * u32::from(a) / 255) as u8
            })
            .collect())
    }

    fn content(
        &mut self,
        el: &'a Element,
        transform: Matrix,
        paint: Paint<'a>,
    ) -> Result<(), String> {
        if el.name == "image" {
            return self.image(el, transform, paint.opacity);
        }
        if el.name == "use" {
            let id = el
                .attr("href")
                .or_else(|| el.attr("xlink:href"))
                .and_then(|v| v.strip_prefix('#'))
                .ok_or("SVG use needs an internal reference")?;
            let referenced = *self.ids.get(id).ok_or("missing SVG use reference")?;
            if self.expand >= 32 {
                return Err("cyclic SVG use reference".into());
            }
            self.expand += 1;
            let transform = transform.times(Matrix::move_by(
                length(el.attr("x"), 0.0)?,
                length(el.attr("y"), 0.0)?,
            ));
            self.node(referenced, transform, paint)?;
            self.expand -= 1;
            return Ok(());
        }
        let paths = shapes(el)?;
        let transform_paths = paths
            .into_iter()
            .map(|path| Path {
                points: path
                    .points
                    .into_iter()
                    .map(|p| transform.point(p))
                    .collect(),
                closed: path.closed,
            })
            .collect::<Vec<_>>();
        self.points += transform_paths
            .iter()
            .map(|path| path.points.len())
            .sum::<usize>();
        if self.points > 45_000 {
            return Err("complex path requires the full SVG renderer".into());
        }
        if !transform_paths.is_empty() {
            self.layer(&transform_paths, transform, paint, el)?;
        }
        for child in &el.children {
            self.node(child, transform, paint)?;
        }
        Ok(())
    }

    fn image(&mut self, element: &Element, transform: Matrix, opacity: f64) -> Result<(), String> {
        let uri = element
            .attr("href")
            .or_else(|| element.attr("xlink:href"))
            .ok_or("missing image source")?;
        let image = (self.image)(uri).ok_or("image requires a decoded raster resource")?;
        let x = length(element.attr("x"), 0.0)?;
        let y = length(element.attr("y"), 0.0)?;
        let width = length(element.attr("width"), f64::from(image.width()))?;
        let height = length(element.attr("height"), f64::from(image.height()))?;
        if width <= 0.0 || height <= 0.0 {
            return Ok(());
        }
        let Some(inverse) = transform.inverse() else {
            return Ok(());
        };
        let corners = [
            (x, y),
            (x + width, y),
            (x, y + height),
            (x + width, y + height),
        ]
        .map(|p| transform.point(p));
        let bounds = |axis: fn(Point) -> f64, cap: usize| {
            let start = corners
                .into_iter()
                .map(axis)
                .fold(f64::INFINITY, f64::min)
                .floor()
                .max(0.0);
            let end = corners
                .into_iter()
                .map(axis)
                .fold(f64::NEG_INFINITY, f64::max)
                .ceil()
                .min(cap as f64);
            start as usize..end as usize
        };
        for row in bounds(|p| p.1, self.img.height) {
            for col in bounds(|p| p.0, self.img.width) {
                let (local_x, local_y) = inverse.point((col as f64 + 0.5, row as f64 + 0.5));
                let u = (local_x - x) / width;
                let v = (local_y - y) / height;
                if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                    continue;
                }
                let sx =
                    (u * f64::from(image.width()) - 0.5).clamp(0.0, f64::from(image.width() - 1));
                let sy =
                    (v * f64::from(image.height()) - 0.5).clamp(0.0, f64::from(image.height() - 1));
                let mut color = image.bilinear(sx, sy);
                color[3] = (f64::from(color[3]) * opacity).round() as u8;
                blend_pixel(&mut self.img.pixels[row * self.img.width + col], color);
            }
        }
        Ok(())
    }

    fn layer(
        &mut self,
        paths: &[Path],
        transform: Matrix,
        paint: Paint<'_>,
        element: &Element,
    ) -> Result<(), String> {
        let (width, height) = (self.img.width, self.img.height);
        let mut mask = vec![false; width * height];
        if let Some(fill) = paint.fill {
            fill_mask(paths, &mut mask, width, height, paint.even_odd);
            self.apply_ink(&mask, fill, transform, paint.opacity * paint.fill_opacity)?;
            mask.fill(false);
        }
        if let Some(stroke) = paint.stroke
            && paint.stroke_width > 0.0
        {
            let [a, b, c, d, _, _] = transform.0;
            let scale = (a.hypot(b) + c.hypot(d)) / 2.0;
            let radius = scale * paint.stroke_width / 2.0;
            if let Some(dash) = element
                .attribute("stroke-dasharray")
                .filter(|dash| *dash != "none")
            {
                let pattern = Numbers::new(dash).all()?;
                let offset = length(element.attribute("stroke-dashoffset"), 0.0)?;
                let declared = length(element.attribute("pathlength"), 0.0)?;
                for path in paths {
                    let unit = if declared > 0.0 {
                        path_length(path) / declared
                    } else {
                        scale
                    };
                    for part in dashed(path, &pattern, unit, offset)? {
                        paint_stroke(&part, &mut mask, (width, height), radius, paint.cap);
                    }
                }
            } else {
                for path in paths {
                    paint_stroke(path, &mut mask, (width, height), radius, paint.cap);
                }
            }
            self.apply_ink(
                &mask,
                stroke,
                transform,
                paint.opacity * paint.stroke_opacity,
            )?;
        }
        Ok(())
    }

    fn apply_ink(
        &mut self,
        mask: &[bool],
        ink: Ink<'_>,
        transform: Matrix,
        opacity: f64,
    ) -> Result<(), String> {
        match ink {
            Ink::Solid(mut color) => {
                color[3] = (f64::from(color[3]) * opacity) as u8;
                self.img.paint(mask, color);
            }
            Ink::Gradient(id) => {
                let definition = self.ids.get(id).ok_or("missing gradient")?;
                let gradient = Gradient::parse(definition)?;
                let Some(inverse) = transform.inverse() else {
                    return Ok(());
                };
                let width = self.img.width;
                for (index, (pixel, &covered)) in self.img.pixels.iter_mut().zip(mask).enumerate() {
                    if covered {
                        let point = inverse
                            .point(((index % width) as f64 + 0.5, (index / width) as f64 + 0.5));
                        let mut color = gradient.sample(point);
                        color[3] = (f64::from(color[3]) * opacity) as u8;
                        blend_pixel(pixel, color);
                    }
                }
            }
        }
        Ok(())
    }
}

fn shapes(el: &Element) -> Result<Vec<Path>, String> {
    let n = |key, default| length(el.attr(key), default);
    let path = match el.name.as_str() {
        "svg" | "g" | "symbol" => return Ok(Vec::new()),
        "path" => return path::parse(el.attr("d").unwrap_or("")),
        "polygon" | "polyline" => {
            let values = Numbers::new(el.attr("points").unwrap_or("")).all()?;
            if !values.len().is_multiple_of(2) {
                return Err("invalid SVG points list".into());
            }
            Path {
                points: values
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|[x, y]| (*x, *y))
                    .collect(),
                closed: el.name == "polygon",
            }
        }
        "rect" => {
            let (x, y, w, h) = (
                n("x", 0.0)?,
                n("y", 0.0)?,
                n("width", 0.0)?,
                n("height", 0.0)?,
            );
            if w <= 0.0 || h <= 0.0 {
                return Ok(Vec::new());
            }
            let a = n("rx", n("ry", 0.0)?)?.clamp(0.0, w * 0.5);
            let b = n("ry", n("rx", 0.0)?)?.clamp(0.0, h * 0.5);
            if a * b == 0.0 {
                Path {
                    points: vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)],
                    closed: true,
                }
            } else {
                let mut points = Vec::new();
                for (step, (cx, cy)) in [
                    (x + w - a, y + b),
                    (x + w - a, y + h - b),
                    (x + a, y + h - b),
                    (x + a, y + b),
                ]
                .into_iter()
                .enumerate()
                {
                    for j in 0..=18 {
                        let angle = (step as f64 - 1.0 + j as f64 / 18.0) * TAU / 4.0;
                        points.push((cx + a * angle.cos(), cy + b * angle.sin()));
                    }
                }
                Path {
                    points,
                    closed: true,
                }
            }
        }
        "circle" | "ellipse" => {
            let (cx, cy) = (n("cx", 0.0)?, n("cy", 0.0)?);
            let radius = n("r", 0.0)?;
            let (rx, ry) = (n("rx", radius)?, n("ry", radius)?);
            if rx <= 0.0 || ry <= 0.0 {
                return Ok(Vec::new());
            }
            let points = (0..180)
                .map(|i| {
                    let angle = f64::from(i) * TAU / 180.0;
                    (cx + rx * angle.cos(), cy + ry * angle.sin())
                })
                .collect();
            Path {
                points,
                closed: true,
            }
        }
        "line" => Path {
            points: vec![
                (n("x1", 0.0)?, n("y1", 0.0)?),
                (n("x2", 0.0)?, n("y2", 0.0)?),
            ],
            closed: false,
        },
        other => return Err(format!("SVG <{other}> requires the full SVG renderer")),
    };
    Ok(vec![path])
}

struct Gradient {
    center: Point,
    end: Point,
    radial: bool,
    stops: Vec<(f64, [u8; 4])>,
}

impl Gradient {
    fn parse(el: &Element) -> Result<Self, String> {
        if el.attr("gradientunits") != Some("userSpaceOnUse") {
            return Err("only user-space gradients are supported".into());
        }
        let number = |name| length(el.attr(name), 0.0);
        let (radial, center, end) = match el.name.as_str() {
            "lineargradient" => (
                false,
                (number("x1")?, number("y1")?),
                (number("x2")?, number("y2")?),
            ),
            "radialgradient" => (true, (number("cx")?, number("cy")?), (number("r")?, 0.0)),
            _ => return Err("invalid gradient reference".into()),
        };
        let mut stops = Vec::new();
        for entry in el
            .children
            .iter()
            .filter(|entry| entry.name == "stop")
            .take(512)
        {
            let offset = opacity(entry.attribute("offset"), 0.0)?;
            let mut ink = color(
                entry.attribute("stop-color").unwrap_or("#000000"),
                [0, 0, 0, 255],
            )?
            .unwrap_or([0; 4]);
            ink[3] =
                (f64::from(ink[3]) * opacity(entry.attribute("stop-opacity"), 1.0)?).round() as u8;
            stops.push((offset, ink));
        }
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok(Self {
            center,
            end,
            radial,
            stops,
        })
    }

    fn sample(&self, (x, y): Point) -> [u8; 4] {
        let (cx, cy) = self.center;
        let (ex, ey) = self.end;
        let t = if self.radial {
            (x - cx).hypot(y - cy) / ex.max(f64::MIN_POSITIVE)
        } else {
            let (dx, dy) = (ex - cx, ey - cy);
            ((x - cx) * dx + (y - cy) * dy) / (dx * dx + dy * dy).max(f64::MIN_POSITIVE)
        };
        let index = self.stops.partition_point(|stop| stop.0 <= t);
        let Some((low, from)) = self.stops.get(index.wrapping_sub(1)) else {
            return self.stops.first().map_or([0; 4], |stop| stop.1);
        };
        let Some((high, to)) = self.stops.get(index) else {
            return *from;
        };
        let mix = (t - low) / (high - low);
        core::array::from_fn(|i| {
            (f64::from(from[i]) * (1.0 - mix) + f64::from(to[i]) * mix).round() as u8
        })
    }
}

fn path_length(path: &Path) -> f64 {
    segments(path)
        .map(|(a, b)| (b.0 - a.0).hypot(b.1 - a.1))
        .sum()
}

fn segments(path: &Path) -> impl Iterator<Item = (Point, Point)> + '_ {
    path.points
        .iter()
        .copied()
        .zip(path.points.iter().copied().cycle().skip(1))
        .take(path.points.len().saturating_sub(usize::from(!path.closed)))
}

fn dashed(path: &Path, pattern: &[f64], scale: f64, offset: f64) -> Result<Vec<Path>, String> {
    if pattern.is_empty() || pattern.len() > 256 || pattern.iter().any(|length| *length < 0.0) {
        return Err("invalid stroke dashes".into());
    }
    let mut lengths: Vec<_> = pattern.iter().map(|length| length * scale).collect();
    if lengths.len() % 2 != 0 {
        lengths.extend_from_within(..);
    }
    let total: f64 = lengths.iter().sum();
    if total < 0.00001 || !total.is_finite() {
        return Ok(vec![path.clone()]);
    }
    let mut index = 0;
    let mut remaining = (offset * scale).rem_euclid(total);
    while remaining >= lengths[index] {
        remaining -= lengths[index];
        index = (index + 1) % lengths.len();
    }
    remaining = lengths[index] - remaining;
    let mut output = Vec::new();
    let mut points = Vec::new();
    let mut pieces = 0;
    for (from, to) in segments(path) {
        let dx = to.0 - from.0;
        let dy = to.1 - from.1;
        let length = dx.hypot(dy);
        let point = |distance| {
            (
                from.0 + dx * (distance / length),
                from.1 + dy * (distance / length),
            )
        };
        let mut at = 0.0;
        while at < length {
            if remaining <= 1e-8 {
                if points.len() > 1 {
                    output.push(Path {
                        points: core::mem::take(&mut points),
                        closed: false,
                    });
                }
                index = (index + 1) % lengths.len();
                remaining = lengths[index];
            }
            pieces += 1;
            if pieces > 45_000 {
                return Err("stroke dash geometry is too complex".into());
            }
            let step = remaining.min(length - at);
            if step > 0.0 && index % 2 == 0 {
                if points.is_empty() {
                    points.push(point(at));
                }
                points.push(point(at + step));
            }
            at += step;
            remaining -= step;
        }
    }
    if points.len() > 1 {
        output.push(Path {
            points,
            closed: false,
        });
    }
    Ok(output)
}

fn fill_mask(paths: &[Path], mask: &mut [bool], width: usize, height: usize, even_odd: bool) {
    let mut intersections: Vec<(f64, i32)> = Vec::new();
    for y in 0..height {
        let row = y as f64 + 0.5;
        intersections.clear();
        for path in paths.iter().filter(|path| path.points.len() >= 3) {
            for (&a, &b) in path.points.iter().zip(path.points.iter().cycle().skip(1)) {
                if a.1.min(b.1) <= row && row < a.1.max(b.1) {
                    intersections.push((
                        a.0 + (row - a.1) * (b.0 - a.0) / (b.1 - a.1),
                        if b.1 > a.1 { 1 } else { -1 },
                    ));
                }
            }
        }
        intersections.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut winding = 0;
        for pair in intersections.windows(2) {
            winding += pair[0].1;
            if if even_odd {
                winding % 2 != 0
            } else {
                winding != 0
            } {
                let left = ((pair[0].0 - 0.5).ceil() as usize).min(width);
                let right = ((pair[1].0 - 0.5).ceil() as usize).min(width);
                mask[y * width + left..y * width + right].fill(true);
            }
        }
    }
}

fn paint_stroke(
    path: &Path,
    mask: &mut [bool],
    (width, height): (usize, usize),
    radius: f64,
    cap: Option<&str>,
) {
    if path.points.len() < 2 {
        return;
    }
    let count = path.points.len() - usize::from(!path.closed);
    for (i, (&a, &b)) in path
        .points
        .iter()
        .zip(path.points.iter().cycle().skip(1))
        .take(count)
        .enumerate()
    {
        let delta = (b.0 - a.0, b.1 - a.1);
        let len = delta.0.hypot(delta.1);
        if len == 0.0 {
            continue;
        }
        let uses_round = |end: bool| {
            path.closed || if end { i + 1 < count } else { i > 0 } || cap == Some("round")
        };
        let square = |end| {
            if !uses_round(end) && cap == Some("square") {
                radius / len
            } else {
                0.0
            }
        };
        let bounds = |a: f64, b: f64, extent: usize| {
            (
                ((a.min(b) - radius * 1.42).floor() as usize).min(extent),
                ((a.max(b) + radius * 1.42).ceil() as usize).min(extent),
            )
        };
        let ((left, right), (top, bottom)) = (bounds(a.0, b.0, width), bounds(a.1, b.1, height));
        for y in top..bottom {
            for x in left..right {
                let p = (x as f64 + 0.5 - a.0, y as f64 + 0.5 - a.1);
                let t = (p.0 * delta.0 + p.1 * delta.1) / (len * len);
                if (t < 0.0 && !uses_round(false) && t < -square(false))
                    || (t > 1.0 && !uses_round(true) && t > 1.0 + square(true))
                {
                    continue;
                }
                let t = t.clamp(-square(false), 1.0 + square(true));
                if (p.0 - delta.0 * t).powi(2) + (p.1 - delta.1 * t).powi(2) <= radius * radius {
                    mask[y * width + x] = true;
                }
            }
        }
    }
}
