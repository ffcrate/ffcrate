use std::{collections::BTreeSet, env, fmt::Write, fs, path::Path};

#[path = "../../scripts/windows-icon.rs"]
mod windows_icon;

fn main() {
    windows_icon::link(Path::new("../../assets/brand/ffcrate.ico"), "ffcrate-setup");
    windows_icon::link(
        Path::new("../../assets/brand/ffcrate.ico"),
        "ffcrate-uninstall",
    );
    let mut generated = String::new();
    for (variable, item) in [
        ("FFCRATE_SETUP_CONFIG", "CONFIG"),
        ("FFCRATE_SETUP_INDEX", "INDEX"),
        ("FFCRATE_SETUP_PACKAGE", "PACKAGE"),
        ("FFCRATE_SETUP_LOADER", "LOADER"),
        ("FFCRATE_SETUP_RUNTIME", "RUNTIME"),
        ("FFCRATE_SETUP_UNINSTALLER", "UNINSTALLER"),
    ] {
        println!("cargo:rerun-if-env-changed={variable}");
        if let Some(file) = env::var_os(variable) {
            let file = fs::canonicalize(file).expect("read installer resource");
            println!("cargo:rerun-if-changed={}", file.display());
            generated.push_str(&format!(
                "pub const {item}: &[u8] = include_bytes!({:?});\n",
                file.to_str()
                    .expect("installer resource path must be Unicode")
            ));
        } else {
            generated.push_str(&format!("pub const {item}: &[u8] = &[];\n"));
        }
    }
    let path = Path::new(&env::var_os("OUT_DIR").unwrap()).join("setup-data.rs");
    fs::write(&path, generated).expect("write installer resource references");
    compile_messages(&path.with_file_name("pack-messages.rs"));
}

fn placeholders(template: &str) -> BTreeSet<&str> {
    let mut names = BTreeSet::new();
    for part in template.split('{').skip(1) {
        let (name, _) = part.split_once('}').expect("close message placeholder");
        assert!(!name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric()));
        names.insert(name);
    }
    assert_eq!(template.matches('{').count(), template.matches('}').count());
    names
}

fn compile_messages(output: &Path) {
    const REGISTRY: &str = "../../crates/foundation/i18n/locales.tsv";
    const CATALOG: &str = "locales/messages.tsv";
    println!("cargo:rerun-if-changed={REGISTRY}");
    println!("cargo:rerun-if-changed={CATALOG}");
    let locales = fs::read_to_string(REGISTRY).expect("read language registry");
    let count = locales.lines().count();
    let source = fs::read_to_string(CATALOG).expect("read packager messages");
    let mut keys = BTreeSet::new();
    let mut names = String::new();
    let mut values = String::new();
    for line in source.lines() {
        let (name, messages) = line.split_once('\t').expect("message ID and translations");
        let messages: Vec<_> = messages.split('\t').collect();
        assert!(keys.insert(name), "duplicate message ID {name}");
        assert_eq!(messages.len(), count, "language columns for {name}");
        let expected = placeholders(messages[0]);
        for message in &messages {
            assert!(!message.is_empty(), "empty translation for {name}");
            assert_eq!(placeholders(message), expected, "arguments for {name}");
        }
        writeln!(names, "    {name},").unwrap();
        writeln!(values, "    {messages:?},").unwrap();
    }
    fs::write(output, format!(
        "#[derive(Clone, Copy)]\npub enum Text {{\n{names}}}\nconst MESSAGES: [[&str; {count}]; {}] = [\n{values}];\n",
        keys.len(),
    )).expect("write compiled translations");
}
