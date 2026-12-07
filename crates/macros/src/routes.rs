use proc_macro::{TokenStream, TokenTree};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

#[derive(Default)]
struct Files {
    pages: Vec<(String, PathBuf, String)>,
    layouts: BTreeMap<String, PathBuf>,
}

pub(crate) fn expand(input: TokenStream) -> Result<TokenStream, String> {
    let mut tokens = input.into_iter();
    let Some(TokenTree::Literal(directory)) = tokens.next() else {
        return Err("use file_routes!(\"src/pages\", PAGE_NAME, PageType)".into());
    };
    let directory = directory.to_string();
    let directory = directory.trim_matches('"');
    let comma = |token| matches!(token, Some(TokenTree::Punct(p)) if p.as_char() == ',');
    if Path::new(directory).is_absolute()
        || directory
            .split('/')
            .any(|part| matches!(part, "" | "." | ".."))
        || !comma(tokens.next())
    {
        return Err("file_routes requires a package-relative directory".into());
    }
    let Some(TokenTree::Ident(name)) = tokens.next() else {
        return Err("file_routes requires a table name".into());
    };
    if !comma(tokens.next()) {
        return Err("file_routes requires a page type".into());
    }
    let page_type: TokenStream = tokens.collect();
    let package = std::env::var("CARGO_MANIFEST_DIR").map_err(|error| error.to_string())?;
    let root = Path::new(&package).join(directory);
    let mut files = Files::default();
    scan(&root, "", &mut files).map_err(|error| format!("{directory}: {error}"))?;
    files.pages.sort();
    let mut shapes = BTreeSet::new();
    let mut items = String::new();
    let mut table = String::new();
    let namespace = name.to_string().to_lowercase();
    let mut layouts = Vec::new();
    for (index, (directory, file)) in files.layouts.iter().enumerate() {
        let module = format!("__ffcrate_{namespace}_layout_{index}");
        let file = file.to_str().ok_or("non-UTF-8 layout path")?;
        writeln!(items, "#[path = {file:?}] mod {module};").unwrap();
        layouts.push((format!("{directory}/"), module));
    }
    for (index, (path, file, directory)) in files.pages.iter().enumerate() {
        let mut captures = BTreeSet::new();
        let mut segments = path.split('/').peekable();
        let mut shape = String::new();
        let mut rank = String::new();
        while let Some(segment) = segments.next() {
            if let Some(capture) = segment
                .strip_prefix(':')
                .or_else(|| segment.strip_prefix('*'))
            {
                if !captures.insert(capture)
                    || (segment.starts_with('*')
                        && segments.peek().is_some_and(|next| !next.is_empty()))
                {
                    return Err(format!("invalid named or catch-all segment in {path}"));
                }
                rank.push(if segment.starts_with(':') { '2' } else { '1' });
                shape.push(segment.as_bytes()[0] as char);
            } else {
                rank.push('3');
                shape.push_str(segment);
            }
            shape.push('/');
        }
        if !shapes.insert(shape) {
            return Err(format!("two route files match the same paths: {path}"));
        }
        let module = format!("__ffcrate_{namespace}_{index}");
        let file = file.to_str().ok_or("non-UTF-8 route path")?;
        writeln!(items, "#[path = {file:?}] mod {module};").unwrap();
        writeln!(
            table,
            "::ffcrate::routing::Route::new({path:?}, {rank:?}, {module}::PAGE)"
        )
        .unwrap();
        write!(table, ".with_layouts(&[").unwrap();
        let branch = format!("{directory}/");
        for (layout, module) in layouts
            .iter()
            .filter(|(layout, _)| branch.starts_with(layout))
        {
            writeln!(
                table,
                "::ffcrate::routing::RouteLayout::new({layout:?}, concat!(module_path!(), \"::\", stringify!({name}), {layout:?}), {module}::layout),"
            )
            .unwrap();
        }
        writeln!(table, "]),").unwrap();
    }
    format!("{items} pub const {name}: &[::ffcrate::routing::Route<{page_type}>] = &[{table}];")
        .parse()
        .map_err(|_| "invalid file route table".into())
}

fn scan(root: &Path, prefix: &str, files: &mut Files) -> Result<(), String> {
    for entry in fs::read_dir(root).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name();
        let name = name.to_str().ok_or("non-UTF-8 route name")?;
        if name != "_layout.rs" && (name.starts_with('_') || name.starts_with('.')) {
            continue;
        }
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        if name == "_layout.rs" {
            if kind.is_file() {
                files.layouts.insert(prefix.into(), entry.path());
            }
            continue;
        }
        if kind.is_dir() {
            scan(
                &entry.path(),
                &format!("{prefix}/{name}", name = part(name)?),
                files,
            )?;
        } else if kind.is_file()
            && let Some(stem) = name.strip_suffix(".rs")
        {
            let route = if stem == "index" {
                format!("{prefix}/")
            } else {
                format!("{prefix}/{}/", part(stem)?)
            };
            files.pages.push((route, entry.path(), prefix.into()));
        }
    }
    Ok(())
}

fn part(name: &str) -> Result<String, String> {
    let (marker, name) = match name.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        Some(capture) => match capture.strip_prefix("...") {
            Some(rest) => ("*", rest),
            None => (":", capture),
        },
        None => ("", name),
    };
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(format!("invalid route segment {name:?}"));
    }
    Ok(format!("{marker}{name}"))
}
