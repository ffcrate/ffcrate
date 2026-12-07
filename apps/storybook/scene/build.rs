use std::{
    env,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

fn main() {
    println!("cargo:rerun-if-changed=src/stories");
    println!("cargo:rerun-if-changed=../assets/trace.path");
    let outlines = ffcrate_icon_font::flatten_svg_path(include_str!("../assets/trace.path"))
        .expect("the Storybook SVG path must be valid");
    let mut source = String::from("const TRACE: &[&[[f32; 2]]] = &[\n");
    for outline in outlines {
        source.push_str(&format!("    &{outline:?},\n"));
    }
    source.push_str("];\n");
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    fs::write(output.join("trace.rs"), source).expect("write the flattened trace");
    if env::var_os("CARGO_FEATURE_NATIVE_STUDIO").is_some() {
        studio_sources(&output);
    }
}

fn studio_sources(output: &Path) {
    let folder = "../assets/icon-source";
    println!("cargo:rerun-if-changed={folder}");
    let mut names: Vec<_> = fs::read_dir(folder)
        .expect("read the icon sources")
        .map(|entry| entry.expect("read the icon source entry").path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
        })
        .map(|path| {
            path.file_name()
                .unwrap()
                .to_str()
                .expect("UTF-8 icon filename")
                .to_owned()
        })
        .collect();
    names.sort_unstable();
    let mut source = String::from("const FONT_ICON_SOURCES: &[(&str, &[u8])] = &[\n");
    for name in names {
        let relative = format!("/{folder}/{name}");
        writeln!(
            source,
            "    ({name:?}, include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), {relative:?}))),"
        )
        .unwrap();
    }
    source.push_str("];\n");
    fs::write(output.join("studio_sources.rs"), source).expect("write the list of icon sources");
}
