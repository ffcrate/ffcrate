use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{STUDIO_BUILD, STUDIO_EXPORT, studio_preview_data};
use ffcrate::{
    BuiltinIcon, Color, Model, Scene,
    desktop::{self, Application},
};
use ffcrate_icon_font::{Options, Pack};

include!(concat!(env!("OUT_DIR"), "/studio_sources.rs"));
const DOC_ICONS: &str = include_str!("../../../../../assets/icons/docs.tsv");

pub fn attach<S: Scene + 'static>(
    app: Application<S>,
    model: &mut Model,
    cache: &Path,
) -> Result<Application<S>, String> {
    let studio = Studio::new(model, cache)?;
    let editor = Arc::new(Mutex::new(studio));
    let builder = editor.clone();
    Ok(app
        .task_with(STUDIO_BUILD, move |input| {
            builder.lock().map_err(|e| e.to_string())?.build(input)
        })
        .task_with(STUDIO_EXPORT, move |input| {
            editor.lock().map_err(|e| e.to_string())?.export(&input)
        }))
}

struct Studio {
    folder: PathBuf,
    build_id: u64,
    latest: Option<Pack>,
}

impl Studio {
    fn new(model: &mut Model, cache: &Path) -> Result<Self, String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let folder = cache.join(format!("ffcrate-icon-studio-{}-{now}", std::process::id()));
        fs::create_dir(&folder).map_err(|e| e.to_string())?;
        let studio = Self {
            folder,
            build_id: 0,
            latest: None,
        };
        let mut paths = Vec::new();
        let mut add = |file: &str, contents: &[u8]| -> Result<(), String> {
            let path = studio.folder.join(file);
            fs::write(&path, contents).map_err(|e| e.to_string())?;
            paths.push(path);
            Ok(())
        };
        for &icon in BuiltinIcon::ALL {
            add(
                &format!("builtin-{}.svg", icon.name()),
                icon.to_svg(Color::BLACK).as_bytes(),
            )?;
        }
        for &(file, contents) in FONT_ICON_SOURCES {
            add(file, contents)?;
        }
        for line in DOC_ICONS.lines() {
            let (name, path) = line
                .split_once('\t')
                .ok_or("invalid documentation icon entry")?;
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"#,
            );
            add(&format!("docs-{name}.svg"), svg.as_bytes())?;
        }
        add(
            "ffcrate.svg",
            include_bytes!("../../../../../assets/brand/ffcrate.svg"),
        )?;
        for (index, path) in paths.iter().enumerate() {
            model.set(format!("studio:sample:{index}"), path.to_string_lossy());
        }
        model.set("studio:sample_count", paths.len().to_string());
        Ok(studio)
    }

    fn build(&mut self, data: Vec<String>) -> Result<String, String> {
        let [family, name, base, paths @ ..] = data.as_slice() else {
            return Err("select artwork before building".into());
        };
        let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        let inkscape = std::env::var_os("FFCRATE_INKSCAPE").map(PathBuf::from);
        let options = Options {
            family,
            enum_name: name,
            base: (!base.is_empty()).then(|| Path::new(base)),
            inkscape: inkscape.as_deref(),
        };
        #[cfg(all(
            feature = "mobile-studio",
            any(target_os = "ios", target_os = "android")
        ))]
        let pack = ffcrate_icon_font::compile_with_bitmap(&paths, &options, |path, _| {
            let side = 256;
            ffcrate_icon_font::Bitmap::rgba(
                side,
                side,
                ffcrate::mobile::rasterize_square(path, side)?,
            )
        })?;
        #[cfg(not(all(
            feature = "mobile-studio",
            any(target_os = "ios", target_os = "android")
        )))]
        let pack = ffcrate_icon_font::compile(&paths, &options)?;
        self.build_id += 1;
        let preview_family = format!("FFView{}B{}", std::process::id(), self.build_id);
        let font = self.folder.join(format!("{preview_family}.ttf"));
        fs::write(&font, pack.preview_font(&preview_family)?).map_err(|e| e.to_string())?;
        desktop::register_font(font)?;
        let mut fields = vec![preview_family];
        for (index, icon) in pack.icons.iter().enumerate() {
            let image = self.folder.join(format!("{}-{index}.bmp", self.build_id));
            fs::write(&image, icon.original.preview_bmp()).map_err(|e| e.to_string())?;
            fields.extend([
                icon.name.clone(),
                (icon.codepoint as u32).to_string(),
                image.to_string_lossy().into_owned(),
            ]);
        }
        self.latest = Some(pack);
        Ok(studio_preview_data(fields))
    }

    fn export(&self, input: &[String]) -> Result<String, String> {
        let file = PathBuf::from(input.first().ok_or("choose a destination")?);
        let bindings = file.with_extension("rs");
        let pack = self
            .latest
            .as_ref()
            .ok_or("build the preview before exporting")?;
        pack.write(&file, &bindings)?;
        if cfg!(any(target_os = "ios", target_os = "android")) {
            return Ok(studio_preview_data(
                [file, bindings].map(|path| path.to_string_lossy().into_owned()),
            ));
        }
        Ok(format!(
            "Saved {} and {}",
            file.file_name().unwrap_or_default().to_string_lossy(),
            bindings.file_name().unwrap_or_default().to_string_lossy()
        ))
    }
}

impl Drop for Studio {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_compiles_every_packaged_icon_into_one_font() {
        let mut model = Model::default();
        let _studio = Studio::new(&mut model, &std::env::temp_dir()).unwrap();
        let count =
            BuiltinIcon::ALL.len() + FONT_ICON_SOURCES.len() + DOC_ICONS.lines().count() + 1;
        assert_eq!(model.number("studio:sample_count") as usize, count);
        let sources: Vec<_> = (0..count)
            .map(|i| PathBuf::from(model.get(&format!("studio:sample:{i}"))))
            .collect();
        let pack = ffcrate_icon_font::compile(
            &sources,
            &Options {
                family: "Factory Example",
                enum_name: "FactoryExample",
                base: None,
                inkscape: None,
            },
        )
        .unwrap();
        assert_eq!(pack.icons.len(), count);
        for icon in BuiltinIcon::ALL {
            let name = format!("Builtin{}", icon.name());
            assert!(pack.icons.iter().any(|entry| entry.name == name), "{name}");
        }
        assert!(pack.preview_font("Factory Example Preview").is_ok());
    }
}
