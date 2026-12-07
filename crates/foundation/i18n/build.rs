use std::{env, fmt::Write, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=locales.tsv");
    let source = fs::read_to_string("locales.tsv").expect("read locale registry");
    let mut variants = String::new();
    let mut list = String::new();
    let mut names = String::new();
    for row in source.lines().filter(|row| !row.is_empty()) {
        let [variant, tag, _, name, direction] = row
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .expect("five columns in the locale registry");
        assert!(
            matches!(direction, "Ltr" | "Rtl"),
            "invalid direction for {tag}"
        );
        writeln!(variants, "    {variant},").unwrap();
        write!(list, "Self::{variant}, ").unwrap();
        writeln!(
            names,
            "    ({tag:?}, {name:?}, TextDirection::{direction}),"
        )
        .unwrap();
    }
    let generated = format!(
        r#"
/// A locale supported by the first-party formatter.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum Locale {{
{variants_default}
}}
impl Locale {{
    pub const ALL: &'static [Self] = &[{list}];
    pub const fn tag(self) -> &'static str {{ LOCALES[self as usize].0 }}
    pub const fn name(self) -> &'static str {{ LOCALES[self as usize].1 }}
    pub const fn direction(self) -> TextDirection {{ LOCALES[self as usize].2 }}
}}
const LOCALES: &[(&str, &str, TextDirection)] = &[
{names}
];
"#,
        variants_default = variants.replacen("    En,", "    #[default]\n    En,", 1)
    );
    let file = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("locales.rs");
    fs::write(file, generated).expect("write locale registry");
}
