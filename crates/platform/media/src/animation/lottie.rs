use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt::Write as _;

use super::{
    Error, gzip,
    images::RasterAsset,
    json::{self, Json},
};

pub(super) const MAX_JSON: usize = 4 * 1024 * 1024;
const MAX_SVG: usize = 8 * 1024 * 1024;
const MAX_ASSETS: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

/// Exact authored colors can be replaced without editing the timeline.
#[derive(Clone, Copy, Debug, Default)]
pub struct Palette<'a>(pub &'a [(Rgba, Rgba)]);

impl Palette<'_> {
    fn resolve(self, color: Rgba) -> Rgba {
        self.0
            .iter()
            .find(|(from, _)| *from == color)
            .map_or(color, |(_, to)| *to)
    }
}

/// A Lottie composition from UTF-8 JSON or Telegram's gzip-wrapped TGS.
pub struct Lottie {
    document: Json,
    images: BTreeMap<String, RasterAsset>,
    size: [u32; 2],
    rate: f64,
    start: f64,
    end: f64,
}

impl Lottie {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        Self::parse_with_assets(bytes, |_| None)
    }

    /// Resolve embedded images and any relative image paths supplied by the caller.
    /// The parser performs no file or network access.
    pub fn parse_with_assets(
        bytes: &[u8],
        mut load: impl FnMut(&str) -> Option<Vec<u8>>,
    ) -> Result<Self, Error> {
        if bytes.len() > MAX_JSON {
            return Err(Error::Limit);
        }
        let expanded;
        let json = if bytes.starts_with(&[31, 139]) {
            expanded = gzip::expand(bytes, MAX_JSON)?;
            &expanded
        } else {
            bytes
        };
        let document = json::parse(core::str::from_utf8(json).map_err(|_| Error::Format)?)?;
        Self::from_document(document, &Json::Empty, &mut load)
    }

    pub(super) fn from_document(
        mut document: Json,
        overrides: &Json,
        load: &mut impl FnMut(&str) -> Option<Vec<u8>>,
    ) -> Result<Self, Error> {
        let defaults = document.field("slots").clone();
        let mut budget = 262_144;
        apply_slots(&mut document, &defaults, overrides, &mut budget, 0)?;
        let size = ["w", "h"].map(|key| number(document.field(key), 0.0));
        let rate = number(document.field("fr"), 0.0);
        let start = number(document.field("ip"), 0.0);
        let end = number(document.field("op"), 0.0);
        if size
            .iter()
            .any(|side| !(1.0..=8192.0).contains(side) || *side != *side as u32 as f64)
            || !(0.1..=240.0).contains(&rate)
            || !(0.0..=100_000.0).contains(&(end - start))
            || end == start
            || !matches!(document.field("layers"), Json::Array(_))
        {
            return Err(Error::Format);
        }
        let mut images = BTreeMap::new();
        let mut memory = 0;
        for asset in document.field("assets").array() {
            let (Some(id), Some(name)) = (asset.field("id").text(), asset.field("p").text()) else {
                continue;
            };
            let raster = if name.starts_with("data:") {
                RasterAsset::data_uri(name)
            } else {
                let directory = asset.field("u").text().unwrap_or_default();
                let path = format!("{directory}{name}");
                super::archive::relative(&path)
                    .then(|| load(&path))
                    .flatten()
                    .and_then(|bytes| RasterAsset::bytes(&bytes))
            };
            if let Some(raster) = raster {
                memory += raster.uri.len()
                    + raster
                        .raster
                        .as_ref()
                        .map_or(0, |image| image.pixels().len());
                if memory > MAX_ASSETS {
                    return Err(Error::Limit);
                }
                images.insert(id.to_string(), raster);
            }
        }
        Ok(Self {
            document,
            images,
            size: size.map(|side| side as u32),
            rate,
            start,
            end,
        })
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// Supply decoded pixels for a referenced asset, including images decoded by a host codec.
    pub fn set_image(&mut self, id: &str, image: ffcrate_image::Image) -> Result<(), Error> {
        if !self
            .document
            .field("assets")
            .array()
            .iter()
            .any(|asset| asset.field("id").text() == Some(id) && asset.field("p").text().is_some())
        {
            return Err(Error::Format);
        }
        let asset = RasterAsset::decoded(image).ok_or(Error::Limit)?;
        let bytes = |image: &RasterAsset| {
            image.uri.len()
                + image
                    .raster
                    .as_ref()
                    .map_or(0, |raster| raster.pixels().len())
        };
        let current: usize = self
            .images
            .iter()
            .filter(|(key, _)| key.as_str() != id)
            .map(|(_, asset)| bytes(asset))
            .sum();
        if current + bytes(&asset) > MAX_ASSETS {
            return Err(Error::Limit);
        }
        self.images.insert(id.to_string(), asset);
        Ok(())
    }

    /// Render a frame into an RGBA image at a resolution chosen by the caller.
    #[cfg(feature = "lottie-raster")]
    pub fn raster(
        &self,
        frame: f64,
        width: u32,
        height: u32,
        palette: Palette<'_>,
    ) -> Result<ffcrate_image::Image, Error> {
        let svg = self.svg_frame(frame, palette)?;
        ffcrate_image::svg::render_with_images(&svg, width, height, 1.0, |uri| {
            self.images
                .values()
                .find(|asset| asset.uri == uri)
                .and_then(|asset| asset.raster.as_ref())
        })
        .map_err(|_| Error::Decode)
    }
    pub fn frames_per_second(&self) -> f64 {
        self.rate
    }
    pub fn duration(&self) -> f64 {
        (self.end - self.start) / self.rate
    }
    pub fn markers(&self) -> impl Iterator<Item = Marker<'_>> {
        self.document
            .field("markers")
            .array()
            .iter()
            .filter_map(|marker| {
                let name = marker.field("cm").text()?;
                let start = marker.field("tm").number()? - self.start;
                let end = start + number(marker.field("dr"), 0.0).max(0.0);
                let count = self.end - self.start;
                (start >= 0.0 && start < count).then_some(Marker {
                    name,
                    start_seconds: start / self.rate,
                    end_seconds: end.min(count) / self.rate,
                })
            })
    }
    pub fn frame_count(&self) -> u32 {
        let length = self.end - self.start;
        length as u32 + u32::from(length > length as u32 as f64)
    }
    pub fn frame_at(&self, seconds: f64, looping: bool) -> u32 {
        if !seconds.is_finite() || seconds <= 0.0 {
            return 0;
        }
        let duration = self.duration();
        let time = if looping {
            seconds % duration
        } else {
            seconds.min(duration)
        };
        ((time * self.rate) as u32).min(self.frame_count() - 1)
    }

    /// Render a standalone SVG frame. All markup is generated by the renderer.
    /// Image data is embedded in the SVG. External URLs are never copied into it.
    pub fn svg(&self, index: u32, palette: Palette<'_>) -> Result<String, Error> {
        if index >= self.frame_count() {
            return Err(Error::Frame);
        }
        self.svg_frame(f64::from(index), palette)
    }

    /// Sample a fractional frame, measured from the composition's in point.
    pub fn svg_frame(&self, frame: f64, palette: Palette<'_>) -> Result<String, Error> {
        if !(0.0..self.end - self.start).contains(&frame) {
            return Err(Error::Frame);
        }
        let [width, height] = self.size;
        let mut renderer = Renderer {
            output: format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
            ),
            assets: self.document.field("assets").array(),
            characters: self.document.field("chars").array(),
            fonts: self.document.field("fonts").field("list").array(),
            images: &self.images,
            palette,
            gradient: 0,
            masks: 0,
            remaining: 65_536,
            rate: self.rate,
        };
        renderer.layers(self.document.field("layers").array(), self.start + frame, 0)?;
        renderer.output.push_str("</svg>");
        if renderer.output.len() > MAX_SVG {
            return Err(Error::Limit);
        }
        Ok(renderer.output)
    }

    /// Returns shape/layer features present in the document outside this renderer's subset.
    pub fn unsupported(&self) -> Vec<&'static str> {
        let mut features = Vec::new();
        let glyphs = !self.document.field("chars").array().is_empty();
        inspect(self.document.field("layers").array(), &mut features, glyphs);
        for asset in self.document.field("assets").array() {
            inspect(asset.field("layers").array(), &mut features, glyphs);
            if let (Some(id), Some(_)) = (asset.field("id").text(), asset.field("p").text()) {
                match self.images.get(id) {
                    None => features.push("missing image"),
                    Some(image) if image.raster.is_none() => {
                        features.push("image requires a host decoder for raster output")
                    }
                    Some(_) => {}
                }
            }
        }
        features.sort_unstable();
        features.dedup();
        features
    }
}

fn apply_slots(
    node: &mut Json,
    defaults: &Json,
    overrides: &Json,
    budget: &mut usize,
    depth: u8,
) -> Result<(), Error> {
    if *budget == 0 || depth > 64 {
        return Err(Error::Limit);
    }
    *budget -= 1;
    if let Some(id) = node.field("sid").text() {
        let override_value = overrides.field(id);
        let fallback = defaults.field(id).field("p");
        let replacement = if matches!(override_value, Json::Empty) {
            fallback
        } else {
            override_value
        };
        if let (Json::Object(values), Json::Object(replace)) = (&mut *node, replacement) {
            for (key, value) in replace {
                if key == "sid" {
                    continue;
                }
                if let Some((_, entry)) = values.iter_mut().find(|(name, _)| name == key) {
                    *entry = value.clone();
                } else {
                    values.push((key.clone(), value.clone()));
                }
            }
        }
    }
    match node {
        Json::Object(entries) => {
            for (key, value) in entries {
                if key != "slots" {
                    apply_slots(value, defaults, overrides, budget, depth + 1)?;
                }
            }
        }
        Json::Array(values) => {
            for value in values {
                apply_slots(value, defaults, overrides, budget, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker<'a> {
    pub name: &'a str,
    pub start_seconds: f64,
    pub end_seconds: f64,
}

fn inspect(layers: &[Json], features: &mut Vec<&'static str>, glyphs: bool) {
    fn shapes(values: &[Json], features: &mut Vec<&'static str>) {
        for value in values {
            match value.field("ty").text() {
                Some("gr") => shapes(value.field("it").array(), features),
                Some(
                    "rc" | "el" | "sh" | "sr" | "fl" | "st" | "tr" | "gf" | "gs" | "tm" | "rp",
                ) => {}
                _ => features.push("shape modifier or geometry"),
            }
        }
    }
    for layer in layers {
        if !matches!(
            layer.field("ty").number(),
            Some(0.0 | 1.0 | 2.0 | 3.0 | 4.0 | 5.0)
        ) {
            features.push("camera or audio layer");
        }
        if layer.field("ty").number() == Some(5.0) {
            if !glyphs {
                features.push("text requires exported glyphs");
            }
            if !layer.field("t").field("a").array().is_empty() {
                features.push("text animator");
            }
        }
        if !matches!(
            layer.field("tt").number(),
            None | Some(0.0 | 1.0 | 2.0 | 3.0 | 4.0)
        ) {
            features.push("unknown track matte mode");
        }
        if layer.field("masksProperties").array().iter().any(|mask| {
            !matches!(
                mask.field("mode").text(),
                Some("a" | "s" | "i" | "n") | None
            ) || scalar(mask.field("x"), 0.0, 0.0) != 0.0
        }) {
            features.push("mask mode or expansion");
        }
        if !layer.field("ef").array().is_empty() || layer.field("ddd").truth() {
            features.push("effect or 3D layer");
        }
        if layer
            .field("bm")
            .number()
            .is_some_and(|mode| mode != 0.0 && blend_mode(mode).is_none())
        {
            features.push("extended blend mode");
        }
        shapes(layer.field("shapes").array(), features);
    }
}

struct Renderer<'a> {
    output: String,
    assets: &'a [Json],
    characters: &'a [Json],
    fonts: &'a [Json],
    images: &'a BTreeMap<String, RasterAsset>,
    palette: Palette<'a>,
    gradient: u32,
    masks: u32,
    remaining: u32,
    rate: f64,
}

impl Renderer<'_> {
    fn step(&mut self, depth: u8) -> Result<(), Error> {
        if depth > 32 || self.output.len() > MAX_SVG || self.remaining == 0 {
            return Err(Error::Limit);
        }
        self.remaining -= 1;
        Ok(())
    }

    fn layers(&mut self, layers: &[Json], time: f64, depth: u8) -> Result<(), Error> {
        self.step(depth)?;
        let indices = layers
            .iter()
            .enumerate()
            .filter_map(|(index, layer)| Some((layer.field("ind").number()? as i64, index)))
            .collect::<BTreeMap<_, _>>();
        let mattes = layers
            .iter()
            .enumerate()
            .map(|(index, layer)| {
                let mode = layer.field("tt").number()?;
                if !matches!(mode, 1.0 | 2.0 | 3.0 | 4.0) {
                    return None;
                }
                let source = match layer.field("tp").number() {
                    Some(id) => indices.get(&(id as i64)).copied(),
                    None => index.checked_sub(1),
                }?;
                (source != index).then_some((source, mode as u8))
            })
            .collect::<Vec<_>>();
        let sources = mattes
            .iter()
            .flatten()
            .map(|&(source, _)| source)
            .collect::<BTreeSet<_>>();
        for (index, layer) in layers.iter().enumerate().rev() {
            self.step(depth)?;
            if layer.field("hd").truth() || sources.contains(&index) || !layer_active(layer, time) {
                continue;
            }
            if let Some((source, mode)) = mattes[index] {
                let mask = self.track_matte(&layers[source], layers, mode, time, depth + 1)?;
                write!(self.output, "<g mask=\"url(#m{mask})\">").unwrap();
            }
            self.layer(layer, layers, time, depth)?;
            if mattes[index].is_some() {
                self.output.push_str("</g>");
            }
        }
        Ok(())
    }

    fn track_matte(
        &mut self,
        source: &Json,
        layers: &[Json],
        mode: u8,
        time: f64,
        depth: u8,
    ) -> Result<u32, Error> {
        let id = self.mask_id();
        self.open_mask(id, if mode <= 2 { "alpha" } else { "luminance" });
        if layer_active(source, time) {
            self.layer(source, layers, time, depth)?;
        }
        self.output.push_str("</mask></defs>");
        if mode % 2 == 1 {
            return Ok(id);
        }
        let inverted = self.mask_id();
        self.open_mask(inverted, "luminance");
        self.mask_rect("white", None);
        self.mask_rect("black", Some(id));
        self.output.push_str("</mask></defs>");
        Ok(inverted)
    }

    fn layer(&mut self, layer: &Json, layers: &[Json], time: f64, depth: u8) -> Result<(), Error> {
        self.step(depth)?;
        let mut transforms = String::new();
        layer_transform(layer, layers, time, 0, &mut transforms)?;
        let opacity = opacity(layer.field("ks").field("o"), time);
        write!(
            self.output,
            "<g transform=\"{transforms}\" opacity=\"{opacity:.5}\""
        )
        .unwrap();
        if let Some(blend) = layer.field("bm").number().and_then(blend_mode) {
            write!(self.output, " style=\"mix-blend-mode:{blend}\"").unwrap();
        }
        self.output.push('>');
        let mask = self.layer_mask(layer, time, depth + 1)?;
        if let Some(id) = mask {
            write!(self.output, "<g mask=\"url(#m{id})\">").unwrap();
        }
        match layer.field("ty").number() {
            Some(4.0) => self.shapes(layer.field("shapes").array(), time, &[], None, depth + 1)?,
            Some(1.0) => {
                let width = number(layer.field("sw"), 0.0).max(0.0);
                let height = number(layer.field("sh"), 0.0).max(0.0);
                if let Some(color) = layer.field("sc").text().and_then(hex_color) {
                    let Rgba(r, g, b, a) = self.palette.resolve(color);
                    write!(self.output, "<rect width=\"{width:.3}\" height=\"{height:.3}\" fill=\"#{r:02x}{g:02x}{b:02x}\" fill-opacity=\"{:.5}\"/>", f64::from(a) / 255.0).unwrap();
                }
            }
            Some(0.0) => self.composition(layer, time, depth + 1)?,
            Some(2.0) => self.image(layer)?,
            Some(5.0) => self.text(layer, time, depth + 1)?,
            _ => {}
        }
        if mask.is_some() {
            self.output.push_str("</g>");
        }
        self.output.push_str("</g>");
        Ok(())
    }

    fn image(&mut self, layer: &Json) -> Result<(), Error> {
        let Some(id) = layer.field("refId").text() else {
            return Ok(());
        };
        let Some(image) = self.images.get(id) else {
            return Ok(());
        };
        let asset = self
            .assets
            .iter()
            .find(|asset| asset.field("id").text() == Some(id))
            .ok_or(Error::Format)?;
        let actual = image.raster.as_ref().map_or([0.0; 2], |image| {
            [f64::from(image.width()), f64::from(image.height())]
        });
        let width = number(asset.field("w"), actual[0]);
        let height = number(asset.field("h"), actual[1]);
        if width <= 0.0 || height <= 0.0 {
            return Ok(());
        }
        if self.output.len() + image.uri.len() > MAX_SVG {
            return Err(Error::Limit);
        }
        write!(self.output, "<image width=\"{width:.3}\" height=\"{height:.3}\" preserveAspectRatio=\"none\" href=\"{}\"/>", image.uri).unwrap();
        Ok(())
    }

    fn text(&mut self, layer: &Json, time: f64, depth: u8) -> Result<(), Error> {
        let frames = layer.field("t").field("d").field("k").array();
        let index = frames
            .partition_point(|frame| number(frame.field("t"), 0.0) <= time)
            .saturating_sub(1);
        let Some(document) = frames.get(index).map(|key| key.field("s")) else {
            return Ok(());
        };
        let Some(text) = document.field("t").text() else {
            return Ok(());
        };
        let size = number(document.field("s"), 0.0);
        if size <= 0.0 || self.characters.is_empty() {
            return Ok(());
        }
        let font_name = document.field("f").text();
        let font = self
            .fonts
            .iter()
            .find(|font| font.field("fName").text() == font_name)
            .unwrap_or(&Json::Empty);
        let family = font.field("fFamily").text();
        let style = font.field("fStyle").text();
        let glyph = |character: char| {
            self.characters.iter().find(|item| {
                item.field("ch").text().is_some_and(|value| {
                    let mut chars = value.chars();
                    chars.next() == Some(character) && chars.next().is_none()
                }) && (family.is_none() || item.field("fFamily").text() == family)
                    && (style.is_none() || item.field("style").text() == style)
            })
        };
        let scale = size / 100.0;
        let tracking = number(document.field("tr"), 0.0) / 1000.0 * size;
        let line_height = number(document.field("lh"), size);
        let baseline = -number(document.field("ls"), 0.0);
        let ink = |value: &Json| {
            self.palette.resolve(rgba(interpolate(
                value,
                &Json::Empty,
                0.0,
                [0.0, 0.0, 0.0, 1.0],
            )))
        };
        let Rgba(r, g, b, a) = ink(document.field("fc"));
        write!(
            self.output,
            "<g fill=\"#{r:02x}{g:02x}{b:02x}\" fill-opacity=\"{:.5}\"",
            f64::from(a) / 255.0
        )
        .unwrap();
        if !document.field("sc").array().is_empty() {
            let Rgba(r, g, b, a) = ink(document.field("sc"));
            let width = number(document.field("sw"), 0.0) / scale;
            write!(self.output, " stroke=\"#{r:02x}{g:02x}{b:02x}\" stroke-opacity=\"{:.5}\" stroke-width=\"{width:.3}\"", f64::from(a) / 255.0).unwrap();
        }
        self.output.push('>');
        let text = text.replace("\r\n", "\n");
        let mut y = baseline;
        for line in text.split(['\r', '\n']) {
            self.step(depth)?;
            let runs = line
                .chars()
                .take(4096)
                .map(|character| {
                    let glyph = glyph(character);
                    let advance =
                        glyph.map_or(size * 0.25, |glyph| number(glyph.field("w"), 0.0) * scale);
                    (glyph, advance + tracking)
                })
                .collect::<Vec<_>>();
            let width = runs.iter().map(|(_, width)| width).sum::<f64>() - tracking;
            let mut x = match document.field("j").number() {
                Some(1.0) => -width,
                Some(2.0) => -width / 2.0,
                _ => 0.0,
            };
            for (glyph, advance) in runs {
                if let Some(glyph) = glyph {
                    write!(
                        self.output,
                        "<g transform=\"translate({x:.3} {y:.3}) scale({scale:.6})\">"
                    )
                    .unwrap();
                    self.glyph(glyph.field("data").field("shapes").array(), time, depth)?;
                    self.output.push_str("</g>");
                }
                x += advance;
            }
            y += line_height;
        }
        self.output.push_str("</g>");
        Ok(())
    }

    fn glyph(&mut self, shapes: &[Json], time: f64, depth: u8) -> Result<(), Error> {
        self.step(depth)?;
        let mut geometry = String::new();
        for shape in shapes {
            self.step(depth)?;
            if shape.field("ty").text() == Some("gr") {
                self.glyph(shape.field("it").array(), time, depth + 1)?;
            } else {
                path(shape, time, &mut geometry);
            }
        }
        if !geometry.is_empty() {
            write!(self.output, "<path d=\"{geometry}\"/>").unwrap();
        }
        Ok(())
    }

    fn composition(&mut self, layer: &Json, time: f64, depth: u8) -> Result<(), Error> {
        let id = layer.field("refId").text();
        let Some(asset) = self
            .assets
            .iter()
            .find(|asset| id.is_some() && asset.field("id").text() == id)
        else {
            return Ok(());
        };
        let stretch = number(layer.field("sr"), 1.0);
        if stretch == 0.0 {
            return Ok(());
        }
        let local = (time - number(layer.field("st"), 0.0)) / stretch;
        let mapped = if matches!(layer.field("tm"), Json::Empty) {
            local
        } else {
            scalar(layer.field("tm"), time, 0.0) * self.rate
        };
        let width = number(layer.field("w"), 0.0);
        let height = number(layer.field("h"), 0.0);
        let clipped = width > 0.0 && height > 0.0;
        if clipped {
            let id = self.mask_id();
            write!(self.output, "<defs><clipPath id=\"m{id}\"><rect width=\"{width:.3}\" height=\"{height:.3}\"/></clipPath></defs><g clip-path=\"url(#m{id})\">").unwrap();
        }
        self.layers(asset.field("layers").array(), mapped, depth)?;
        if clipped {
            self.output.push_str("</g>");
        }
        Ok(())
    }

    fn layer_mask(&mut self, layer: &Json, time: f64, depth: u8) -> Result<Option<u32>, Error> {
        let mut previous = None;
        for mask in layer.field("masksProperties").array() {
            self.step(depth)?;
            let mode = mask.field("mode").text().unwrap_or("a");
            if mode == "n" {
                continue;
            }
            if !matches!(mode, "a" | "s" | "i") {
                continue;
            }
            let mut geometry = String::new();
            bezier(mask.field("pt"), time, &mut geometry);
            if geometry.is_empty() {
                continue;
            }
            let invert = mask.field("inv").truth();
            let alpha = opacity(mask.field("o"), time);
            let id = self.mask_id();
            self.open_mask(id, "luminance");
            if invert {
                self.mask_rect("white", None);
            }
            let color = if invert { "black" } else { "white" };
            write!(
                self.output,
                "<path d=\"{geometry}\" fill=\"{color}\" opacity=\"{alpha:.5}\"/>"
            )
            .unwrap();
            self.output.push_str("</mask></defs>");
            let output = self.mask_id();
            self.open_mask(output, "luminance");
            match mode {
                "a" => {
                    if let Some(previous) = previous {
                        self.mask_rect("white", Some(previous));
                    }
                    self.mask_rect("white", Some(id));
                }
                "s" | "i" => {
                    if let Some(previous) = previous {
                        write!(self.output, "<g mask=\"url(#m{previous})\">").unwrap();
                    }
                    if mode == "s" {
                        self.mask_rect("white", None);
                        self.mask_rect("black", Some(id));
                    } else {
                        self.mask_rect("white", Some(id));
                    }
                    if previous.is_some() {
                        self.output.push_str("</g>");
                    }
                }
                _ => {}
            }
            self.output.push_str("</mask></defs>");
            previous = Some(output);
        }
        Ok(previous)
    }

    fn mask_id(&mut self) -> u32 {
        let id = self.masks;
        self.masks += 1;
        id
    }

    fn open_mask(&mut self, id: u32, kind: &str) {
        write!(self.output, "<defs><mask id=\"m{id}\" mask-type=\"{kind}\" maskUnits=\"userSpaceOnUse\" x=\"-32768\" y=\"-32768\" width=\"65536\" height=\"65536\">").unwrap();
    }

    fn mask_rect(&mut self, ink: &str, mask: Option<u32>) {
        write!(
            self.output,
            "<rect x=\"-32768\" y=\"-32768\" width=\"65536\" height=\"65536\" fill=\"{ink}\""
        )
        .unwrap();
        if let Some(id) = mask {
            write!(self.output, " mask=\"url(#m{id})\"").unwrap();
        }
        self.output.push_str("/>");
    }

    fn shapes<'a>(
        &mut self,
        shapes: &'a [Json],
        time: f64,
        inherited: &[&'a Json],
        inherited_trim: Option<&'a Json>,
        depth: u8,
    ) -> Result<(), Error> {
        self.step(depth)?;
        let mut paints = inherited.to_vec();
        let transform_shape = shapes
            .iter()
            .find(|shape| shape.field("ty").text() == Some("tr"));
        if let Some(value) = transform_shape {
            let tx = transform(value, time);
            let alpha = opacity(value.field("o"), time);
            write!(self.output, "<g transform=\"{tx}\" opacity=\"{alpha:.5}\">").unwrap();
        }
        let trim = shapes
            .iter()
            .find(|shape| shape.field("ty").text() == Some("tm") && !shape.field("hd").truth())
            .or(inherited_trim);
        let repeater = shapes.iter().rposition(|shape| {
            shape.field("ty").text() == Some("rp") && !shape.field("hd").truth()
        });
        let ordinary = &shapes[repeater.map_or(0, |index| index + 1)..];
        if !inherited.is_empty() {
            let geometry = self.geometry(ordinary, time, depth)?;
            for paint in inherited {
                self.paint(&geometry, paint, trim, time)?;
            }
        }
        for (index, shape) in ordinary.iter().enumerate().rev() {
            self.step(depth)?;
            if shape.field("hd").truth() {
                continue;
            }
            match shape.field("ty").text() {
                Some("fl" | "st" | "gf" | "gs") => {
                    let geometry = self.geometry(&ordinary[..index], time, depth)?;
                    self.paint(&geometry, shape, trim, time)?;
                    paints.push(shape);
                }
                Some("gr") => {
                    self.shapes(shape.field("it").array(), time, &paints, trim, depth + 1)?
                }
                _ => {}
            }
        }
        if let Some(index) = repeater {
            self.repeat(
                &shapes[..index],
                &shapes[index],
                time,
                &paints,
                trim,
                depth + 1,
            )?;
        }
        if transform_shape.is_some() {
            self.output.push_str("</g>");
        }
        Ok(())
    }

    fn repeat<'a>(
        &mut self,
        shapes: &'a [Json],
        repeater: &Json,
        time: f64,
        paints: &[&'a Json],
        trim: Option<&'a Json>,
        depth: u8,
    ) -> Result<(), Error> {
        let count = scalar(repeater.field("c"), time, 0.0).max(0.0);
        if count > 1024.0 {
            return Err(Error::Limit);
        }
        let copies = count as usize + usize::from(count > count as usize as f64);
        let offset = scalar(repeater.field("o"), time, 0.0);
        if offset.abs() > 1024.0 {
            return Err(Error::Limit);
        }
        let transform = repeater.field("tr");
        let [x, y] = spatial(transform.field("p"), time);
        let [anchor_x, anchor_y] = property(transform.field("a"), time, [0.0, 0.0]);
        let scale = property(transform.field("s"), time, [100.0, 100.0]);
        let rotation = scalar(transform.field("r"), time, 0.0);
        let skew = scalar(transform.field("sk"), time, 0.0);
        let axis = scalar(transform.field("sa"), time, 0.0);
        let start = opacity(transform.field("so"), time);
        let end = opacity(transform.field("eo"), time);
        let above = repeater.field("m").number() == Some(2.0);
        for order in 0..copies {
            self.step(depth)?;
            let copy = if above { order } else { copies - order - 1 };
            let step = offset + copy as f64;
            let [sx, sy] = scale.map(|value| repeater_scale(value / 100.0, offset, copy));
            if !sx.is_finite() || !sy.is_finite() {
                return Err(Error::Limit);
            }
            let alpha =
                start + (end - start) * copy as f64 / copies.saturating_sub(1).max(1) as f64;
            write!(
                self.output,
                "<g opacity=\"{alpha:.5}\" transform=\"translate({:.3} {:.3}) translate({anchor_x:.3} {anchor_y:.3}) scale({sx:.5} {sy:.5}) rotate({:.3}) rotate({axis:.3}) skewX({:.3}) rotate({:.3}) translate({:.3} {:.3})\">",
                x * step, y * step, rotation * step, -skew * step, -axis, -anchor_x, -anchor_y,
            ).unwrap();
            self.shapes(shapes, time, paints, trim, depth)?;
            self.output.push_str("</g>");
        }
        Ok(())
    }

    fn geometry(&mut self, shapes: &[Json], time: f64, depth: u8) -> Result<String, Error> {
        let mut paths = String::new();
        for shape in shapes {
            self.step(depth)?;
            if !shape.field("hd").truth() {
                path(shape, time, &mut paths);
            }
            if paths.len() > MAX_SVG {
                return Err(Error::Limit);
            }
        }
        Ok(paths)
    }

    fn paint(
        &mut self,
        paths: &str,
        paint: &Json,
        trim: Option<&Json>,
        time: f64,
    ) -> Result<(), Error> {
        if paths.is_empty() {
            return Ok(());
        }
        #[cfg(feature = "lottie-raster")]
        let trimmed = trim
            .map(|trim| {
                let start = scalar(trim.field("s"), time, 0.0).clamp(0.0, 100.0) / 100.0;
                let end = scalar(trim.field("e"), time, 100.0).clamp(0.0, 100.0) / 100.0;
                let offset = scalar(trim.field("o"), time, 0.0) / 360.0;
                super::trim::geometry(
                    paths,
                    start,
                    end,
                    offset,
                    trim.field("m").number() == Some(2.0),
                )
            })
            .transpose()?;
        #[cfg(feature = "lottie-raster")]
        let (paths, trim) = (trimmed.as_deref().unwrap_or(paths), None::<&Json>);
        if paths.is_empty() {
            return Ok(());
        }
        let mode = paint.field("ty").text().unwrap_or_default();
        let stroke = matches!(mode, "st" | "gs");
        let attribute = if stroke { "stroke" } else { "fill" };
        let alpha = opacity(paint.field("o"), time);
        let (color, alpha) = if matches!(mode, "gf" | "gs") {
            (self.gradient(paint, time)?, alpha)
        } else {
            let Rgba(r, g, b, a) = self.palette.resolve(rgba(property::<4>(
                paint.field("c"),
                time,
                [0.0, 0.0, 0.0, 1.0],
            )));
            (
                format!("#{r:02x}{g:02x}{b:02x}"),
                alpha * f64::from(a) / 255.0,
            )
        };
        write!(
            self.output,
            "<path d=\"{paths}\" {attribute}=\"{color}\" {attribute}-opacity=\"{alpha:.5}\""
        )
        .unwrap();
        if stroke {
            let width = scalar(paint.field("w"), time, 1.0).max(0.0);
            let cap = match paint.field("lc").number() {
                Some(2.0) => "round",
                Some(3.0) => "square",
                _ => "butt",
            };
            let join = match paint.field("lj").number() {
                Some(2.0) => "round",
                Some(3.0) => "bevel",
                _ => "miter",
            };
            write!(self.output, " fill=\"none\" stroke-width=\"{width:.3}\" stroke-linecap=\"{cap}\" stroke-linejoin=\"{join}\"").unwrap();
            if let Some(trim) = trim {
                let start = scalar(trim.field("s"), time, 0.0).clamp(0.0, 100.0);
                let end = scalar(trim.field("e"), time, 100.0).clamp(0.0, 100.0);
                let size = (end - start).abs();
                let offset = -start.min(end) - scalar(trim.field("o"), time, 0.0) / 3.6;
                write!(self.output, " pathLength=\"100\" stroke-dasharray=\"{size:.4} {:.4}\" stroke-dashoffset=\"{offset:.4}\"", 100.0 - size).unwrap();
            } else {
                let mut dash = Vec::new();
                let mut offset = 0.0;
                for item in paint.field("d").array() {
                    let value = scalar(item.field("v"), time, 0.0);
                    match item.field("n").text() {
                        Some("d" | "g") => dash.push(format!("{:.3}", value.max(0.0))),
                        Some("o") => offset = value,
                        _ => {}
                    }
                }
                if !dash.is_empty() {
                    write!(
                        self.output,
                        " stroke-dasharray=\"{}\" stroke-dashoffset=\"{offset:.3}\"",
                        dash.join(" ")
                    )
                    .unwrap();
                }
            }
        } else if paint.field("r").number() == Some(2.0) {
            self.output.push_str(" fill-rule=\"evenodd\"");
        }
        self.output.push_str("/>");
        Ok(())
    }

    fn gradient(&mut self, paint: &Json, time: f64) -> Result<String, Error> {
        let id = self.gradient;
        self.gradient += 1;
        let [x, y] = property(paint.field("s"), time, [0.0, 0.0]);
        let [end_x, end_y] = property(paint.field("e"), time, [0.0, 0.0]);
        let radial = paint.field("t").number() == Some(2.0);
        let tag = if radial {
            let square = (end_x - x) * (end_x - x) + (end_y - y) * (end_y - y);
            let radius = sqrt(square);
            write!(self.output, "<defs><radialGradient id=\"g{id}\" gradientUnits=\"userSpaceOnUse\" cx=\"{x:.3}\" cy=\"{y:.3}\" r=\"{radius:.3}\">").unwrap();
            "radialGradient"
        } else {
            write!(self.output, "<defs><linearGradient id=\"g{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"{x:.3}\" y1=\"{y:.3}\" x2=\"{end_x:.3}\" y2=\"{end_y:.3}\">").unwrap();
            "linearGradient"
        };
        let gradient = paint.field("g");
        let count = number(gradient.field("p"), 0.0).clamp(1.0, 256.0) as usize;
        let (from, to, mix) = samples(gradient.field("k"), time);
        let read = |index| {
            blend(
                from.array()
                    .get(index)
                    .and_then(Json::number)
                    .unwrap_or(0.0),
                to.array().get(index).and_then(Json::number),
                mix,
            )
        };
        if from.array().len() < count * 4 {
            return Err(Error::Format);
        }
        let mut colors: Vec<_> = (0..count)
            .map(|index| {
                let index = index * 4;
                (
                    read(index).clamp(0.0, 1.0),
                    [read(index + 1), read(index + 2), read(index + 3)],
                )
            })
            .collect();
        let mut opacity: Vec<_> = (count * 4..from.array().len().saturating_sub(1))
            .step_by(2)
            .take(256)
            .map(|index| (read(index).clamp(0.0, 1.0), [read(index + 1)]))
            .collect();
        colors.sort_by(|a, b| a.0.total_cmp(&b.0));
        opacity.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut offsets: Vec<_> = colors
            .iter()
            .map(|stop| stop.0)
            .chain(opacity.iter().map(|stop| stop.0))
            .collect();
        offsets.sort_by(f64::total_cmp);
        offsets.dedup();
        for offset in offsets {
            let [r, g, b] = gradient_value(&colors, offset, [0.0; 3]);
            let [alpha] = gradient_value(&opacity, offset, [1.0]);
            let Rgba(r, g, b, a) = self.palette.resolve(rgba([r, g, b, alpha]));
            write!(self.output, "<stop offset=\"{offset:.5}\" stop-color=\"#{r:02x}{g:02x}{b:02x}\" stop-opacity=\"{:.5}\"/>", f64::from(a) / 255.0).unwrap();
        }
        write!(self.output, "</{tag}></defs>").unwrap();
        Ok(format!("url(#g{id})"))
    }
}

fn gradient_value<const N: usize>(
    stops: &[(f64, [f64; N])],
    at: f64,
    default: [f64; N],
) -> [f64; N] {
    let target = stops.partition_point(|stop| stop.0 <= at);
    let Some((start, a)) = stops.get(target.wrapping_sub(1)) else {
        return stops.first().map_or(default, |stop| stop.1);
    };
    let Some((end, b)) = stops.get(target) else {
        return *a;
    };
    let t = (at - start) / (end - start);
    core::array::from_fn(|index| blend(a[index], Some(b[index]), t))
}

fn layer_active(layer: &Json, time: f64) -> bool {
    time >= number(layer.field("ip"), f64::NEG_INFINITY)
        && time < number(layer.field("op"), f64::INFINITY)
}

fn blend_mode(mode: f64) -> Option<&'static str> {
    Some(match mode {
        1.0 => "multiply",
        2.0 => "screen",
        3.0 => "overlay",
        4.0 => "darken",
        5.0 => "lighten",
        6.0 => "color-dodge",
        7.0 => "color-burn",
        8.0 => "hard-light",
        9.0 => "soft-light",
        10.0 => "difference",
        11.0 => "exclusion",
        _ => return None,
    })
}
fn layer_transform(
    layer: &Json,
    layers: &[Json],
    time: f64,
    depth: u8,
    out: &mut String,
) -> Result<(), Error> {
    if depth > 32 {
        return Err(Error::Limit);
    }
    if let Some(parent) = layer.field("parent").number()
        && let Some(layer) = layers
            .iter()
            .find(|item| item.field("ind").number() == Some(parent))
    {
        layer_transform(layer, layers, time, depth + 1, out)?;
    }
    out.push_str(&transform_oriented(
        layer.field("ks"),
        time,
        layer.field("ao").truth(),
    ));
    out.push(' ');
    Ok(())
}

fn transform(value: &Json, time: f64) -> String {
    transform_oriented(value, time, false)
}

fn repeater_scale(scale: f64, offset: f64, copy: usize) -> f64 {
    let whole = offset as i32;
    let fraction = offset - f64::from(whole);
    let partial = 1.0 + (scale - 1.0) * fraction.abs();
    let mut result = if fraction < 0.0 {
        1.0 / partial
    } else {
        partial
    };
    let exponent = whole + copy as i32;
    let mut power = exponent.unsigned_abs();
    let mut base = if exponent < 0 { 1.0 / scale } else { scale };
    while power != 0 {
        if power & 1 != 0 {
            result *= base;
        }
        base *= base;
        power >>= 1;
    }
    result
}

fn transform_oriented(value: &Json, time: f64, auto_orient: bool) -> String {
    let [ax, ay] = property(value.field("a"), time, [0.0, 0.0]);
    let position = value.field("p");
    let [x, y] = spatial(position, time);
    let [sx, sy] = property(value.field("s"), time, [100.0, 100.0]).map(|entry| entry / 100.0);
    let mut r = scalar(value.field("r"), time, 0.0);
    if auto_orient {
        let [a, b] = spatial(position, time - 0.001);
        let [c, d] = spatial(position, time + 0.001);
        r += heading(c - a, d - b);
    }
    let sk = scalar(value.field("sk"), time, 0.0);
    let axis = scalar(value.field("sa"), time, 0.0);
    format!(
        "translate({x:.3} {y:.3}) rotate({r:.3}) rotate({axis:.3}) skewX({:.3}) rotate({:.3}) scale({sx:.5} {sy:.5}) translate({:.3} {:.3})",
        -sk, -axis, -ax, -ay
    )
}

fn spatial(position: &Json, time: f64) -> [f64; 2] {
    if position.field("s").truth() {
        return ["x", "y"].map(|part| scalar(position.field(part), time, 0.0));
    }
    let (a, b, key, time) = segment(position, time);
    if let Some(key) = key
        && !key.field("to").array().is_empty()
        && !key.field("ti").array().is_empty()
    {
        let t = eased(key, time, 0);
        let u = 1.0 - t;
        return core::array::from_fn(|index| {
            let a = component(a, index).unwrap_or(0.0);
            let b = component(b, index).unwrap_or(a);
            let c = a + component(key.field("to"), index).unwrap_or(0.0);
            let d = b + component(key.field("ti"), index).unwrap_or(0.0);
            u * u * u * a + 3.0 * u * u * t * c + 3.0 * u * t * t * d + t * t * t * b
        });
    }
    interpolate(a, b, key.map_or(0.0, |key| eased(key, time, 0)), [0.0, 0.0])
}

fn heading(x: f64, y: f64) -> f64 {
    use core::f64::consts::{FRAC_PI_2, PI};
    let length = sqrt(x * x + y * y);
    if length <= f64::EPSILON || !length.is_finite() {
        return 0.0;
    }
    let cosine = x / length;
    let (mut low, mut high) = (0.0, PI);
    for _ in 0..18 {
        let middle = (low + high) / 2.0;
        if sine(middle + FRAC_PI_2) > cosine {
            low = middle;
        } else {
            high = middle;
        }
    }
    y.signum() * (low + high) / 2.0 * 180.0 / PI
}

fn path(shape: &Json, time: f64, out: &mut String) {
    match shape.field("ty").text() {
        Some("rc" | "el") => {
            let [x, y] = property(shape.field("p"), time, [0.0, 0.0]);
            let [w, h] = property(shape.field("s"), time, [0.0, 0.0]).map(|size| size.abs() / 2.0);
            if w == 0.0 || h == 0.0 {
                return;
            }
            let direction = shape.field("d").number() != Some(3.0);
            if shape.field("ty").text() == Some("el") {
                write!(
                    out,
                    "M{} {y}a{w} {h} 0 1 {} {} 0a{w} {h} 0 1 {} {} 0z",
                    x - w,
                    direction as u8,
                    w * 2.0,
                    direction as u8,
                    -w * 2.0
                )
                .unwrap();
            } else {
                let r = scalar(shape.field("r"), time, 0.0).clamp(0.0, w.min(h));
                let (left, top, right, bottom) = (x - w, y - h, x + w, y + h);
                write!(out, "M{} {top}", left + r).unwrap();
                if direction {
                    write!(out, "H{}Q{right} {top} {right} {}V{}Q{right} {bottom} {} {bottom}H{}Q{left} {bottom} {left} {}V{}Q{left} {top} {} {top}z",
                        right-r, top+r, bottom-r, right-r, left+r, bottom-r, top+r, left+r).unwrap();
                } else {
                    write!(out, "Q{left} {top} {left} {}V{}Q{left} {bottom} {} {bottom}H{}Q{right} {bottom} {right} {}V{}Q{right} {top} {} {top}z",
                        top+r, bottom-r, left+r, right-r, bottom-r, top+r, right-r).unwrap();
                }
            }
        }
        Some("sr") => polystar(shape, time, out),
        Some("sh") => bezier(shape.field("ks"), time, out),
        _ => {}
    }
}

fn bezier(shape: &Json, time: f64, out: &mut String) {
    let (from, to, mix) = samples(shape, time);
    let from = from.array().first().unwrap_or(from);
    let to = to.array().first().unwrap_or(to);
    let vertices = from.field("v").array();
    if vertices.is_empty() || vertices.len() > 4096 {
        return;
    }
    let coords = |field: &str, index| {
        let a = from.field(field).array().get(index).unwrap_or(&Json::Empty);
        let b = to.field(field).array().get(index).unwrap_or(&Json::Empty);
        interpolate(a, b, mix, [0.0, 0.0])
    };
    let [x, y] = coords("v", 0);
    write!(out, "M{x:.3} {y:.3}").unwrap();
    let closed = from.field("c").truth();
    for index in 1..vertices.len() + usize::from(closed) {
        let [x, y] = coords("v", index - 1);
        let [out_x, out_y] = coords("o", index - 1);
        let next = index % vertices.len();
        let [end_x, end_y] = coords("v", next);
        let [in_x, in_y] = coords("i", next);
        write!(
            out,
            "C{:.3} {:.3} {:.3} {:.3} {end_x:.3} {end_y:.3}",
            x + out_x,
            y + out_y,
            end_x + in_x,
            end_y + in_y
        )
        .unwrap();
    }
    if closed {
        out.push('z');
    }
}

fn polystar(shape: &Json, time: f64, out: &mut String) {
    use core::f64::consts::{FRAC_PI_2, PI, TAU};
    let [cx, cy] = property(shape.field("p"), time, [0.0, 0.0]);
    let points = scalar(shape.field("pt"), time, 0.0).clamp(0.0, 512.0) as usize;
    if points < 2 {
        return;
    }
    let star = shape.field("sy").number() != Some(2.0);
    let count = points * if star { 2 } else { 1 };
    let direction = if shape.field("d").number() == Some(3.0) {
        -1.0
    } else {
        1.0
    };
    let angle = scalar(shape.field("r"), time, 0.0) * PI / 180.0 - FRAC_PI_2;
    let step = direction * TAU / count as f64;
    let outer = scalar(shape.field("or"), time, 0.0);
    let inner = scalar(shape.field("ir"), time, outer);
    let round_outer = scalar(shape.field("os"), time, 0.0).clamp(0.0, 100.0) / 100.0;
    let round_inner = scalar(shape.field("is"), time, 0.0).clamp(0.0, 100.0) / 100.0;
    let vertex = |index: usize| {
        let a = angle + index as f64 * step;
        let inside = star && index % 2 != 0;
        let (radius, round) = if inside {
            (inner, round_inner)
        } else {
            (outer, round_outer)
        };
        let (sin, cos) = (sine(a), sine(a + FRAC_PI_2));
        let tangent = direction * round * radius * if star { 0.47829 } else { 0.25 };
        (
            cx + radius * cos,
            cy + radius * sin,
            -sin * tangent,
            cos * tangent,
        )
    };
    let first = vertex(0);
    write!(out, "M{:.3} {:.3}", first.0, first.1).unwrap();
    let mut previous = first;
    for index in 1..=count {
        let end = if index == count { first } else { vertex(index) };
        write!(
            out,
            "C{:.3} {:.3} {:.3} {:.3} {:.3} {:.3}",
            previous.0 + previous.2,
            previous.1 + previous.3,
            end.0 - end.2,
            end.1 - end.3,
            end.0,
            end.1
        )
        .unwrap();
        previous = end;
    }
    out.push('z');
}

fn sine(angle: f64) -> f64 {
    use core::f64::consts::{PI, TAU};
    let mut value = angle % TAU;
    if value > PI {
        value -= TAU;
    }
    if value < -PI {
        value += TAU;
    }
    let square = value * value;
    let mut result = value;
    let mut term = value;
    for i in 1..=10 {
        let pair = f64::from(i * 2);
        term *= -square / (pair * (pair + 1.0));
        result += term;
    }
    result
}

fn samples(value: &Json, time: f64) -> (&Json, &Json, f64) {
    let (from, to, key, fraction) = segment(value, time);
    (from, to, key.map_or(0.0, |key| eased(key, fraction, 0)))
}

fn segment(value: &Json, time: f64) -> (&Json, &Json, Option<&Json>, f64) {
    let payload = value.field("k");
    if !value.field("a").truth() {
        return (payload, &Json::Empty, None, 0.0);
    }
    let frames = payload.array();
    let next = frames.partition_point(|key| number(key.field("t"), 0.0) <= time);
    if next == 0 {
        return (
            frames.first().map_or(&Json::Empty, |key| key.field("s")),
            &Json::Empty,
            None,
            0.0,
        );
    }
    let current = &frames[next - 1];
    let end = current.field("e");
    let start = match current.field("s") {
        Json::Empty => frames
            .get(next.wrapping_sub(2))
            .map_or(&Json::Empty, |last| last.field("e")),
        value => value,
    };
    let Some(following) = frames.get(next) else {
        return (start, &Json::Empty, None, 0.0);
    };
    if current.field("h").truth() {
        return (start, &Json::Empty, None, 0.0);
    }
    let from_time = number(current.field("t"), time);
    let to_time = number(following.field("t"), time);
    let t = if to_time <= from_time {
        0.0
    } else {
        ((time - from_time) / (to_time - from_time)).clamp(0.0, 1.0)
    };
    let to = if matches!(end, Json::Empty) {
        following.field("s")
    } else {
        end
    };
    (start, to, Some(current), t)
}

fn eased(current: &Json, time: f64, index: usize) -> f64 {
    let easing = |node: &Json, key, fallback| {
        let value = node.field(key);
        component(value, index)
            .or_else(|| component(value, 0))
            .unwrap_or(fallback)
    };
    let outgoing = current.field("o");
    let incoming = current.field("i");
    ease(
        time,
        [easing(outgoing, "x", 0.0), easing(outgoing, "y", 0.0)],
        [easing(incoming, "x", 1.0), easing(incoming, "y", 1.0)],
    )
}

fn component(value: &Json, index: usize) -> Option<f64> {
    let scalar = if index == 0 { value.number() } else { None };
    scalar.or_else(|| value.array().get(index).and_then(Json::number))
}
fn interpolate<const N: usize>(a: &Json, b: &Json, t: f64, default: [f64; N]) -> [f64; N] {
    core::array::from_fn(|index| {
        blend(
            component(a, index).unwrap_or(default[index]),
            component(b, index),
            t,
        )
    })
}
fn property<const N: usize>(value: &Json, time: f64, default: [f64; N]) -> [f64; N] {
    let (a, b, key, time) = segment(value, time);
    core::array::from_fn(|index| {
        let t = key.map_or(0.0, |key| eased(key, time, index));
        blend(
            component(a, index).unwrap_or(default[index]),
            component(b, index),
            t,
        )
    })
}
fn scalar(value: &Json, time: f64, default: f64) -> f64 {
    property(value, time, [default])[0]
}
fn opacity(value: &Json, time: f64) -> f64 {
    (scalar(value, time, 100.0) / 100.0).clamp(0.0, 1.0)
}
fn blend(from: f64, to: Option<f64>, t: f64) -> f64 {
    to.map_or(from, |to| from * (1.0 - t) + to * t)
}
fn number(value: &Json, fallback: f64) -> f64 {
    value.number().unwrap_or(fallback)
}
fn rgba(value: [f64; 4]) -> Rgba {
    let [r, g, b, a] = value.map(|item| (item.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
    Rgba(r, g, b, a)
}
fn hex_color(color: &str) -> Option<Rgba> {
    let color = color.strip_prefix('#')?;
    if color.len() != 6 || !color.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some(Rgba(
        u8::from_str_radix(&color[..2], 16).ok()?,
        u8::from_str_radix(&color[2..4], 16).ok()?,
        u8::from_str_radix(&color[4..], 16).ok()?,
        255,
    ))
}
fn ease(t: f64, first: [f64; 2], second: [f64; 2]) -> f64 {
    if first[0] == first[1] && second[0] == second[1] {
        return t;
    }
    let curve = |u: f64, a: f64, b: f64| 3.0 * (1.0 - u) * u * ((1.0 - u) * a + u * b) + u * u * u;
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..16 {
        let u = (low + high) / 2.0;
        if curve(u, first[0].clamp(0.0, 1.0), second[0].clamp(0.0, 1.0)) < t {
            low = u;
        } else {
            high = u;
        }
    }
    curve((low + high) / 2.0, first[1], second[1])
}
fn sqrt(value: f64) -> f64 {
    if value <= 0.0 {
        return 0.0;
    }
    let mut guess = f64::from_bits((value.to_bits() >> 1) + (1023u64 << 51));
    for _ in 0..7 {
        guess = (guess + value / guess) / 2.0;
    }
    guess
}

#[cfg(test)]
mod tests {
    use super::*;
    const ART: &str = r#"{"w":100,"h":60,"fr":30,"ip":0,"op":30,"layers":[{"ty":4,"ip":0,"op":30,"ks":{"p":{"a":1,"k":[{"t":0,"s":[5,10]},{"t":20,"s":[45,20]}]}},"shapes":[{"ty":"el","s":{"k":[20,14]},"p":{"k":[0,0]}},{"ty":"fl","c":{"k":[1,0,0,1]},"o":{"k":100}}]}]}"#;

    #[test]
    fn color_replacement_and_timing_use_the_same_geometry_for_json_and_tgs() {
        let file = Lottie::parse(ART.as_bytes()).unwrap();
        let gzip = include_bytes!("test-sticker.tgs");
        let compressed = Lottie::parse(gzip).unwrap();
        assert_eq!(file.size(), [100, 60]);
        assert_eq!(file.frame_at(1.5, true), 15);
        assert!(file.unsupported().is_empty());
        let palette = Palette(&[(Rgba(255, 0, 0, 255), Rgba(11, 138, 150, 255))]);
        let frame = file.svg(10, palette).unwrap();
        assert!(frame.contains("translate(25.000 15.000)"));
        assert!(frame.contains("fill=\"#0b8a96\""));
        assert_eq!(compressed.svg(10, palette).unwrap(), frame);
        let mut corrupted = gzip.to_vec();
        let index = corrupted.len() - 8;
        corrupted[index] ^= 1;
        assert!(matches!(Lottie::parse(&corrupted), Err(Error::Format)));
    }

    #[test]
    #[cfg(feature = "lottie-raster")]
    fn repeater_keeps_its_style_and_uses_each_copy_opacity() {
        let document = br#"{
            "w":60,"h":24,"fr":30,"ip":0,"op":30,
            "layers":[{"ty":4,"ip":0,"op":30,"shapes":[
                {"ty":"rc","p":{"k":[3,12]},"s":{"k":[6,6]}},
                {"ty":"rp","c":{"k":3},"o":{"k":0.5},"m":2,"tr":{
                    "p":{"k":[18,0]},"so":{"k":100},"eo":{"k":25}}},
                {"ty":"fl","c":{"k":[1,0,0,1]}}
            ]}]
        }"#;
        let clip = Lottie::parse(document).unwrap();
        assert!(clip.unsupported().is_empty());
        let frame = clip.raster(0.0, 60, 24, Palette::default()).unwrap();
        let alpha = |x: usize| frame.pixels()[(12 * 60 + x) * 4 + 3];
        assert_eq!(alpha(3), 0);
        assert_eq!(alpha(12), 255);
        assert!((158..=160).contains(&alpha(30)));
        assert!((63..=65).contains(&alpha(48)));
        assert_eq!(repeater_scale(0.5, -0.5, 2), 1.0 / 3.0);
    }

    #[test]
    fn slotted_properties_can_follow_theme_keyframes() {
        let json = ART.replace(
            r#""c":{"k":[1,0,0,1]}"#,
            r#""c":{"sid":"accent","k":[1,0,0,1]}"#,
        );
        let document = json::parse(&json).unwrap();
        let theme = json::parse(
            r#"{"rules":[{"id":"accent","type":"Color","keyframes":[
            {"frame":0,"value":[0,0,1]},{"frame":20,"value":[0,1,1]}]}]}"#,
        )
        .unwrap();
        let overrides = super::super::theme::overrides(&theme, "art").unwrap();
        let themed = Lottie::from_document(document, &overrides, &mut |_| None).unwrap();
        let svg = themed.svg_frame(10.0, Palette::default()).unwrap();
        assert!(svg.contains("fill=\"#0080ff\""));
    }

    #[test]
    #[cfg(feature = "lottie-raster")]
    fn parent_styles_and_blend_modes_apply_to_nested_shapes() {
        let source = r##"{"w":12,"h":10,"ip":0,"op":2,"fr":30,"layers":[
          {"ty":4,"ip":0,"op":2,"bm":1,"shapes":[
            {"ty":"gr","it":[{"ty":"rc","p":{"k":[6,5]},"s":{"k":[8,6]}},{"ty":"tr"}]},
            {"ty":"fl","c":{"k":[0.8,0.5,0.5,1]}},{"ty":"st","c":{"k":[1,1,1,1]},"w":{"k":1}}
          ]},{"ty":1,"ip":0,"op":2,"sw":12,"sh":10,"sc":"#808080"}]}"##;
        let clip = Lottie::parse(source.as_bytes()).unwrap();
        let svg = clip.svg(0, Palette::default()).unwrap();
        assert!(svg.contains("fill=\"#cc8080\""));
        assert!(svg.contains("stroke=\"#ffffff\""));
        assert!(clip.unsupported().is_empty());
        let frame = clip.raster(0.0, 12, 10, Palette::default()).unwrap();
        let center = 4 * (12 * 5 + 6);
        assert_eq!(&frame.pixels()[center..center + 4], &[102, 64, 64, 255]);
    }

    #[test]
    #[cfg(feature = "lottie-raster")]
    fn gradient_opacity_and_precomposition_clip_survive_svg_rasterization() {
        let source = br#"{"w":20,"h":8,"ip":0,"op":2,"fr":30,"assets":[
          {"id":"shape","layers":[{"ty":4,"shapes":[
            {"ty":"rc","p":{"k":[10,4]},"s":{"k":[20,8]}},
            {"ty":"gf","t":1,"s":{"k":[0,0]},"e":{"k":[10,0]},
             "g":{"p":2,"k":{"k":[0,1,0,0,1,0,0,1,0,0,1,1]}}}
          ]}]}],"layers":[{"ty":0,"refId":"shape","w":10,"h":8}]}"#;
        let clip = Lottie::parse(source).unwrap();
        let frame = clip.raster(0.0, 20, 8, Palette::default()).unwrap();
        let alpha = |x: usize| frame.pixels()[4 * (20 * 4 + x) + 3];
        assert!((25..70).contains(&alpha(1)));
        assert!((195..242).contains(&alpha(8)));
        assert_eq!(alpha(15), 0);
    }

    #[test]
    #[cfg(feature = "lottie-raster")]
    fn a_hidden_matte_modulates_a_raster_image_and_can_be_inverted() {
        let pixels = ffcrate_image::Image::rgba(1, 1, [12, 88, 192, 255].to_vec())
            .unwrap()
            .encode_png();
        let source = r##"{"w":12,"h":10,"ip":0,"op":2,"fr":30,"assets":[
            {"id":"photo","p":"badge.png","w":12,"h":10}],"layers":[
            {"ty":1,"ind":9,"hd":true,"ip":0,"op":2,"sw":6,"sh":10,"sc":"#ffffff","ks":{"o":{"k":50}}},
            {"ty":2,"ind":12,"ip":0,"op":2,"refId":"photo","tt":1,"tp":9}]}"##;
        let test = |source: &str, alpha: [u8; 2]| {
            let clip = Lottie::parse_with_assets(source.as_bytes(), |path| {
                assert_eq!(path, "badge.png");
                Some(pixels.clone())
            })
            .unwrap();
            assert!(clip.unsupported().is_empty());
            let frame = clip.raster(0.0, 12, 10, Palette::default()).unwrap();
            assert_eq!(frame.pixels()[(12 * 5 + 2) * 4 + 3], alpha[0]);
            assert_eq!(frame.pixels()[(12 * 5 + 9) * 4 + 3], alpha[1]);
        };
        test(source, [127, 0]);
        test(&source.replace("\"tt\":1", "\"tt\":2"), [128, 255]);
    }
}
