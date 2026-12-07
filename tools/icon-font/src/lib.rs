//! Compile tintable TrueType icon glyphs and strongly typed Rust bindings.

mod bitmap;
mod font;
mod native;
use ffcrate_image::svg::path;
mod svg;

pub use bitmap::Bitmap;

use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

pub struct Options<'a> {
    pub family: &'a str,
    pub enum_name: &'a str,
    pub base: Option<&'a Path>,
    /// Optional full SVG renderer for authoring artwork with advanced effects.
    pub inkscape: Option<&'a Path>,
}

pub struct Icon {
    pub name: String,
    pub codepoint: char,
    pub original: Bitmap,
}

pub struct Pack {
    pub family: String,
    pub postscript: String,
    pub font: Vec<u8>,
    pub bindings: String,
    pub icons: Vec<Icon>,
}

/// Flatten an SVG path's `d` attribute into outlines for a vector stroke.
/// Closed contours repeat their starting point.
pub fn flatten_svg_path(data: &str) -> Result<Vec<Vec<[f32; 2]>>, String> {
    path::parse(data).map(|paths| {
        paths
            .into_iter()
            .map(|path| {
                let mut points: Vec<_> = path
                    .points
                    .into_iter()
                    .map(|(x, y)| [x as f32, y as f32])
                    .collect();
                if path.closed
                    && points.first() != points.last()
                    && let Some(first) = points.first().copied()
                {
                    points.push(first);
                }
                points
            })
            .collect()
    })
}

pub fn compile(files: &[PathBuf], options: &Options<'_>) -> Result<Pack, String> {
    compile_with_bitmap(files, options, native::bitmap)
}

/// Compile artwork using the host decoder for bitmap formats other than BMP.
/// SVG and BMP use the existing icon compiler entry points.
pub fn compile_with_bitmap(
    files: &[PathBuf],
    options: &Options<'_>,
    mut bitmap: impl FnMut(&Path, &[u8]) -> Result<Bitmap, String>,
) -> Result<Pack, String> {
    if files.is_empty() || files.len() > 512 {
        return Err("select between 1 and 512 artworks".into());
    }
    let family = family_name(options.family)?;
    let ps = family.chars().filter(|c| *c != ' ').collect::<String>();
    let name = identifier(options.enum_name);
    let mut font = match options.base {
        Some(path) => font::Font::read(&read(path, 48 * 1024 * 1024)?)?,
        None => font::Font::new(),
    };
    let mut icon_ids = BTreeSet::new();
    let mut artwork: Vec<_> = files
        .iter()
        .map(|file| {
            let stem = file
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or("Icon");
            (identifier(stem), file)
        })
        .collect();
    artwork.sort_by(|(a, _), (b, _)| a.cmp(b));
    let mut icons = Vec::new();
    let mut codes = (0xe000_u32..=0xf8ff).filter_map(char::from_u32);
    for (name, path) in artwork {
        if !icon_ids.insert(name.clone()) {
            return Err(format!(
                "duplicate Rust icon name {name}. Rename one of the inputs."
            ));
        }
        let original = rasterize_with_bitmap(path, options.inkscape, &mut bitmap)
            .map_err(|err| format!("{}: {err}", path.display()))?;
        let code = codes
            .find(|c| !font.cmap.contains_key(&(*c as u32)))
            .ok_or("private-use codepoint range exhausted")?;
        let is_svg = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"));
        font.append(code, &original, !is_svg)
            .map_err(|err| format!("{}: {err}", path.display()))?;
        icons.push(Icon {
            name,
            codepoint: code,
            original,
        });
    }
    let bindings = generate_bindings(&name, &family, &ps, &icons);
    Ok(Pack {
        font: font.finish(&family, &ps)?,
        family,
        postscript: ps,
        bindings,
        icons,
    })
}

pub fn rasterize(path: &Path, inkscape: Option<&Path>) -> Result<Bitmap, String> {
    rasterize_with_bitmap(path, inkscape, &mut native::bitmap)
}

fn rasterize_with_bitmap(
    path: &Path,
    inkscape: Option<&Path>,
    bitmap: &mut impl FnMut(&Path, &[u8]) -> Result<Bitmap, String>,
) -> Result<Bitmap, String> {
    let raw = read(path, 12 * 1024 * 1024)?;
    let extension = path
        .extension()
        .and_then(|text| text.to_str())
        .unwrap_or("");
    if extension.eq_ignore_ascii_case("svg") {
        let text = svg::normalize(std::str::from_utf8(&raw).map_err(|_| "SVG must be UTF-8")?)?;
        if let Some(renderer) = inkscape {
            return flatten(&text, renderer);
        }
        if let Ok(bitmap) = native::vector(text.as_bytes()) {
            return Ok(bitmap);
        }
        return svg::render(&text).map_err(|error| {
            format!("{error}. Use an outlined SVG, BMP, or an optional Inkscape renderer.")
        });
    }
    if extension.eq_ignore_ascii_case("bmp") {
        bitmap::bmp(&raw)
    } else {
        bitmap(path, &raw)
    }
}

fn read(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    File::open(path)
        .and_then(|input| input.take(limit + 1).read_to_end(&mut data))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if data.len() as u64 > limit {
        return Err("input file is too large".into());
    }
    Ok(data)
}

fn flatten(svg: &str, renderer: &Path) -> Result<Bitmap, String> {
    let scratch = Scratch::new()?;
    let source = scratch.0.join("source.svg");
    let raster = scratch.0.join("preview.png");
    fs::write(&source, svg).map_err(|error| error.to_string())?;
    let result = Command::new(renderer)
        .arg(&source)
        .args(["--export-type=png", "--export-width=512"])
        .arg(format!("--export-filename={}", raster.display()))
        .current_dir(&scratch.0)
        .output()
        .map_err(|e| format!("could not start Inkscape: {e}"))?;
    if !result.status.success() {
        return Err(format!(
            "Inkscape could not flatten the SVG: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        ));
    }
    native::bitmap(&raster, &read(&raster, 12 * 1024 * 1024)?)
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let path = root.join(format!(
            "ffcrate-icon-{}-{now}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).map_err(|e| e.to_string())?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        for name in ["source.svg", "preview.png"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

fn family_name(value: &str) -> Result<String, String> {
    let family = value.trim();
    if family.is_empty()
        || family.len() > 31
        || !family
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b' ' | b'-'))
        || !family.bytes().any(|c| c.is_ascii_alphanumeric())
    {
        return Err("font family needs 1 to 31 ASCII letters, digits, spaces or hyphens".into());
    }
    Ok(family.into())
}

fn identifier(value: &str) -> String {
    let mut out = String::new();
    for word in value
        .split(|c: char| !(c.is_alphabetic() || c.is_ascii_digit()))
        .filter(|word| !word.is_empty())
    {
        let mut chars = word.chars();
        out.extend(chars.next().unwrap().to_uppercase());
        out.push_str(chars.as_str());
    }
    if out.is_empty() {
        out = "Icon".into();
    }
    if !out.starts_with(|c: char| c.is_ascii_alphabetic()) || out == "Self" {
        out.insert_str(0, "Icon");
    }
    out
}

fn generate_bindings(name: &str, family: &str, ps: &str, icons: &[Icon]) -> String {
    use std::fmt::Write;
    let mut result = format!(
        "// Generated by ffcrate-icon. Regenerate together with the matching TTF.\n#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]\n#[repr(u32)]\npub enum {name} {{\n"
    );
    for icon in icons {
        writeln!(result, "    {} = 0x{:X},", icon.name, icon.codepoint as u32).unwrap();
    }
    write!(result,"}}\n\nimpl ffcrate::IconGlyph for {name} {{\n    const FONT_FAMILY: &'static str = {family:?};\n    const POSTSCRIPT_NAME: &'static str = {ps:?};\n\n    fn codepoint(self) -> char {{\n        char::from_u32(self as u32).expect(\"generated Unicode scalar\")\n    }}\n}}\n").unwrap();
    result
}

impl Pack {
    /// A copy with a unique family name for a process-local preview of the same glyphs.
    pub fn preview_font(&self, family: &str) -> Result<Vec<u8>, String> {
        let family = family_name(family)?;
        let ps = family.replace(' ', "");
        font::Font::read(&self.font)?.finish(&family, &ps)
    }

    pub fn write(&self, font: &Path, bindings: &Path) -> Result<(), String> {
        if font == bindings {
            return Err("font and Rust output must use separate paths".into());
        }
        if bindings.exists()
            && !read(bindings, 1024 * 1024)?.starts_with(b"// Generated by ffcrate-icon.")
        {
            return Err(format!(
                "{} is an existing Rust source file. Choose a different output.",
                bindings.display()
            ));
        }
        for (path, bytes) in [
            (font, self.font.as_slice()),
            (bindings, self.bindings.as_bytes()),
        ] {
            if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(folder).map_err(|e| e.to_string())?;
            }
            fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/storybook/assets")
    }

    #[test]
    fn merging_keeps_the_base_mapping_and_generates_a_new_tintable_icon() {
        let base = assets().join("ffcrate-display.ttf");
        let existing = font::Font::read(&fs::read(&base).unwrap()).unwrap();
        let pack = compile(
            &[assets().join("icon-source/arrow-left.svg")],
            &Options {
                family: "Factory Navigation",
                enum_name: "NavIcon",
                base: Some(&base),
                inkscape: None,
            },
        )
        .unwrap();
        let merged = font::Font::read(&pack.font).unwrap();
        for (code, glyph) in &existing.cmap {
            assert_eq!(merged.cmap.get(code), Some(glyph));
        }
        assert_eq!(merged.cmap.len(), existing.cmap.len() + 1);
        let icon = &pack.icons[0];
        assert_ne!(merged.cmap[&(icon.codepoint as u32)], 0);
        assert!(
            pack.bindings
                .contains("enum NavIcon {\n    ArrowLeft = 0xE000,")
        );
        assert!(
            pack.bindings
                .contains("const FONT_FAMILY: &'static str = \"Factory Navigation\";")
        );
        assert_eq!(
            font::Font::read(&pack.preview_font("Preview 1").unwrap())
                .unwrap()
                .cmap,
            merged.cmap
        );
        let checksum = pack
            .font
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(u32::from_be_bytes)
            .fold(0_u32, u32::wrapping_add);
        assert_eq!(checksum, 0xb1b0_afba);
    }

    #[test]
    fn portable_svg_repairs_the_canvas_and_preserves_holes() {
        let source = r##"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">
        <icons:svg width="24px" height="24px">
            <defs><path id="dial" d="M10 2 A8 8 0 1 0 10 18 A8 8 0 1 0 10 2 Z M8 8 H12 V12 H8 Z" fill-rule="evenodd"/></defs>
            <g transform="translate(2,2)"><use href="#dial"/></g>
        </icons:svg>"##;
        let normalized = svg::normalize(source).unwrap();
        assert!(!normalized.contains("DOCTYPE"));
        assert!(normalized.contains("xmlns:icons=\"http://www.w3.org/2000/svg\""));
        assert!(normalized.contains("viewBox=\"0 0 24 24\""));
        let original = svg::render(&normalized).unwrap();
        let outlined = original.outline(1024, false).unwrap();
        assert_eq!(outlined.len(), 2);
        let area = |contour: &Vec<(i16, i16)>| {
            contour
                .iter()
                .zip(contour.iter().cycle().skip(1))
                .map(|(&(x, y), &(a, b))| i64::from(x) * i64::from(b) - i64::from(a) * i64::from(y))
                .sum::<i64>()
        };
        assert!(area(&outlined[0]) * area(&outlined[1]) < 0);
    }

    #[test]
    fn opaque_bitmap_import_extracts_the_symbol_from_a_solid_background() {
        let mut bitmap = Bitmap::rgba(16, 16, vec![[252, 252, 252, 255]; 256]).unwrap();
        for row in bitmap
            .pixels
            .as_chunks_mut::<16>()
            .0
            .iter_mut()
            .take(15)
            .skip(1)
        {
            row[7..9].fill([30, 20, 15, 255]);
        }
        let outline = bitmap.outline(1024, true).unwrap();
        assert_eq!(outline.len(), 1);
        let (left, right) = outline[0]
            .iter()
            .fold((i16::MAX, i16::MIN), |(left, right), &(x, _)| {
                (left.min(x), right.max(x))
            });
        assert!(right - left < 150);
    }
}
