use ffcrate::{
    Action, ActionKind, Align, ColorRole, FileDialog, ImageFit, Model, Node, View, WindowCommand,
    classes, component, hooks::Scope,
};

use crate::{Accent, Border, Muted, Positive, Surface, Text, button, caption, field, label, title};

const ADD: u64 = 301;
const BASE: u64 = 302;
const CLEAR: u64 = 303;
const EXAMPLE: u64 = 304;
const FAMILY: u64 = 305;
const ENUM: u64 = 306;
const EXPORT: u64 = 307;
const PREVIEW_SCOPE: u64 = 39_203;
const SELECT_GLYPH: u64 = 50_000;
const TINT: u64 = 310;
pub const BUILD_TASK: u64 = 311;
pub const EXPORT_TASK: u64 = 312;
const EXPORT_DOCUMENTS: u64 = 313;
const ARTWORK: &[&str] = &["svg", "png", "bmp", "jpg", "jpeg", "webp", "tif", "tiff"];

fn panel() -> Node {
    Node::column()
        .padding(17.0)
        .gap(10.0)
        .radius(11.0)
        .background_role(Surface)
        .border_role(Border)
}
fn path_key(index: usize) -> String {
    format!("studio:path:{index}")
}
fn sample_key(index: usize) -> String {
    format!("studio:sample:{index}")
}
fn glyph_key(index: usize, field: &str) -> String {
    format!("studio:glyph:{index}:{field}")
}

fn files(model: &Model) -> Vec<String> {
    (0..model.number("studio:path_count").clamp(0, 512) as usize)
        .map(|i| model.get(&path_key(i)).to_owned())
        .collect()
}

fn file_label(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn pack_name(model: &Model, key: &str, default: &'static str) -> String {
    let value = model.get(key);
    if value.is_empty() {
        default.into()
    } else {
        value.into()
    }
}

pub(crate) fn page(model: &Model, view: &View) -> Vec<Node> {
    let selected = files(model);
    let busy = model.get("studio:busy") == "yes";
    let count = model.number("studio:glyph_count").max(0) as usize;
    let base = model.get("studio:base");
    let sources = if selected.is_empty() {
        "Choose SVG or bitmap artwork, or load the example.".into()
    } else if selected.len() > 6 {
        format!("{} artworks selected", selected.len())
    } else {
        selected
            .iter()
            .map(|path| file_label(path))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let message = model.get("studio:status");
    let form = panel()
        .child(
            Node::row().gap(8.0).children([
                button("Add artwork…", ADD, true).enabled(!busy),
                button("Attach TTF…", BASE, false).enabled(!busy),
                button("Load example", EXAMPLE, false).enabled(!busy),
                button("Clear inputs", CLEAR, false)
                    .enabled(!busy && (!selected.is_empty() || !base.is_empty())),
            ]),
        )
        .child(caption(sources))
        .child(caption(if base.is_empty() {
            "Base font  ·  New TrueType font".into()
        } else {
            format!("Base font  ·  {}", file_label(base))
        }))
        .child(
            Node::row().gap(13.0).children([
                Node::column()
                    .flex(1.0)
                    .gap(5.0)
                    .child(label("Font family", 13.0, Muted))
                    .child(
                        field(
                            &pack_name(model, "studio:family", "Demo Icons"),
                            "Demo Icons",
                            911,
                            FAMILY,
                            false,
                        )
                        .enabled(!busy),
                    ),
                Node::column()
                    .flex(1.0)
                    .gap(5.0)
                    .child(label("Rust enum", 13.0, Muted))
                    .child(
                        field(
                            &pack_name(model, "studio:enum", "FactoryIcon"),
                            "FactoryIcon",
                            912,
                            ENUM,
                            false,
                        )
                        .enabled(!busy),
                    ),
            ]),
        )
        .child(Node::row().gap(8.0).align(Align::Center).children([
            button("Build preview", BUILD_TASK, true).enabled(!busy && !selected.is_empty()),
            button("Export TTF and Rust…", EXPORT, false).enabled(!busy && count > 0),
            if count > 0 {
                crate::appearance::checkmark()
            } else {
                Node::spacer().width(0.0)
            },
            label(message, 13.0, Positive).wrap(true).flex(1.0),
        ]));
    vec![form, Scope::render(model, view, PREVIEW_SCOPE, previews)]
}

#[component]
fn previews(cx: &mut Scope<'_>) -> Node {
    let query = use_state(String::new);
    let filter = cx.on("icon-filter", ActionKind::Change, |event| {
        query.set(event, event.action.value.clone());
    });
    let model = cx.model();
    let count = model.number("studio:glyph_count").clamp(0, 512) as usize;
    let index = model.number("studio:index").max(0) as usize;
    let tint = (model.number("studio:tint") as usize) % 3;
    let palette = [Positive, Accent, ColorRole::Info];
    let glyph_color = palette[tint];
    let query_lower = query.get().to_lowercase();
    let rows: Vec<_> = (0..count)
        .filter(|&i| {
            let name = model.get(&glyph_key(i, "name"));
            let code = model
                .get(&glyph_key(i, "code"))
                .parse::<u32>()
                .unwrap_or_default();
            name.to_lowercase().contains(&query_lower)
                || format!("u+{code:04x}").contains(&query_lower)
        })
        .collect();
    let selected = if rows.contains(&index) {
        Some(index)
    } else {
        rows.first().copied()
    };
    let height = (rows.len().div_ceil(3) as f32 * 104.0).clamp(90.0, 275.0);
    let grid = Node::virtual_rows().key(915).height(height).row_height(104.0).overscan(1)
        .children(rows.chunks(3).map(|row| {
            let pair = |glyphs: bool| {
                Node::grid().flex(1.0).classes(classes!("grid-cols-3 gap-2"))
                    .children(row.iter().map(|&i| {
                        let name = model.get(&glyph_key(i, "name"));
                        let graphic = if glyphs {
                            let glyph = model.get(&glyph_key(i, "code")).parse::<u32>().ok().and_then(char::from_u32);
                            glyph.map_or_else(Node::spacer, |code|
                                Node::font_glyph(model.get("studio:preview_font"), code)
                                    .font_size(44.0).height(59.0).color_role(glyph_color)
                            )
                        } else {
                            Node::picture().src(model.get(&glyph_key(i, "image")))
                                .height(59.0).fit(ImageFit::Contain)
                        };
                        Node::pressable().key(52_000 + i as u64 + u64::from(glyphs)*512)
                            .action(SELECT_GLYPH + i as u64).height(96.0)
                            .classes(classes!("flex-col items-stretch p-1 rounded-md bg-field hover:bg-accent-soft"))
                            .classes(if selected == Some(i) { classes!("border-accent") } else { classes!("border-border") })
                            .child(graphic).child(label(name, 11.0, Text))
                    }))
            };
            Node::row().gap(12.0).children([pair(false), pair(true)])
        }));
    let detail = if let Some(index) = selected {
        let name = model.get(&glyph_key(index, "name"));
        let code = model
            .get(&glyph_key(index, "code"))
            .parse::<u32>()
            .unwrap_or_default();
        format!("{name}   ·   U+{code:04X}   ·   {} of {count}", rows.len())
    } else if count > 0 {
        "No matching icons.".into()
    } else {
        "Build a preview to compare the icon set.".into()
    };
    panel()
        .child(
            Node::row()
                .gap(7.0)
                .align(Align::Center)
                .child(
                    field(
                        query.get(),
                        "Filter by icon name or codepoint",
                        916,
                        filter,
                        false,
                    )
                    .flex(1.0),
                )
                .child(button("Change tint", TINT, false).enabled(count > 0)),
        )
        .child(label(detail, 12.0, Muted))
        .child(
            Node::row().gap(12.0).children([
                Node::column()
                    .flex(1.0)
                    .child(title("Original artwork", 17.0)),
                Node::column()
                    .flex(1.0)
                    .child(title("TrueType glyphs", 17.0)),
            ]),
        )
        .child(grid)
}

fn invalidate(model: &mut Model) {
    model.set("studio:glyph_count", "0");
    model.set("studio:index", "0");
    model.set("studio:status", "");
}

fn set_files(model: &mut Model, paths: Vec<String>) {
    model.set("studio:path_count", paths.len().to_string());
    for (index, path) in paths.into_iter().enumerate() {
        model.set(path_key(index), path);
    }
    invalidate(model);
}

fn build_preview(model: &mut Model, commands: &mut Vec<WindowCommand>) {
    let paths = files(model);
    if paths.is_empty() {
        return;
    }
    let mut input = vec![
        pack_name(model, "studio:family", "Demo Icons"),
        pack_name(model, "studio:enum", "FactoryIcon"),
        model.get("studio:base").into(),
    ];
    input.extend(paths);
    model.set("studio:busy", "yes");
    model.set("studio:status", "Building preview…");
    commands.push(WindowCommand::RunTaskWith {
        task: BUILD_TASK,
        input,
    });
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    if action.target == 916
        && action.kind == ActionKind::Change
        && Scope::dispatch(model, action, commands, PREVIEW_SCOPE, previews)
    {
        return true;
    }
    let pick = |id, dialog| WindowCommand::ChooseFiles { action: id, dialog };
    match (action.id, action.kind) {
        (ADD, ActionKind::Press) => commands.push(pick(
            ADD,
            FileDialog::open("Add icon artwork", ARTWORK).multiple(true),
        )),
        (BASE, ActionKind::Press) => commands.push(pick(
            BASE,
            FileDialog::open("Attach an existing TrueType font", &["ttf"]),
        )),
        (EXPORT, ActionKind::Press) => commands.push(pick(
            EXPORT,
            FileDialog::open("Export icon font and Rust bindings", &["ttf"]).save(format!(
                "{}.ttf",
                pack_name(model, "studio:family", "Demo Icons")
            )),
        )),
        (ADD, ActionKind::FilesSelected) => {
            let mut paths = files(model);
            for path in &action.files {
                if !paths.contains(path) && paths.len() < 512 {
                    paths.push(path.clone());
                }
            }
            set_files(model, paths);
        }
        (BASE, ActionKind::FilesSelected) => {
            if let Some(base) = action.files.first() {
                model.set("studio:base", base);
                invalidate(model);
            }
        }
        (EXPORT, ActionKind::FilesSelected) => {
            model.set("studio:busy", "yes");
            model.set("studio:status", "Exporting font and bindings…");
            commands.push(WindowCommand::RunTaskWith {
                task: EXPORT_TASK,
                input: action.files.clone(),
            });
        }
        (EXAMPLE, ActionKind::Press) => {
            let paths = (0..model.number("studio:sample_count").clamp(0, 512) as usize)
                .map(|index| model.get(&sample_key(index)).to_owned())
                .collect();
            set_files(model, paths);
            model.set("studio:base", "");
            build_preview(model, commands);
        }
        (CLEAR, ActionKind::Press) => {
            set_files(model, Vec::new());
            model.set("studio:base", "");
        }
        (FAMILY | ENUM, ActionKind::Change | ActionKind::Submit) => {
            let key = if action.id == FAMILY {
                "studio:family"
            } else {
                "studio:enum"
            };
            if model.get(key) != action.value {
                model.set(key, &action.value);
                invalidate(model);
            }
        }
        (id, ActionKind::Press) if (SELECT_GLYPH..SELECT_GLYPH + 512).contains(&id) => {
            model.set("studio:index", (id - SELECT_GLYPH).to_string());
        }
        (TINT, ActionKind::Press) => model.set(
            "studio:tint",
            ((model.number("studio:tint") + 1) % 3).to_string(),
        ),
        (BUILD_TASK, ActionKind::Press) => build_preview(model, commands),
        (BUILD_TASK, ActionKind::TaskSucceeded) => {
            model.set("studio:busy", "no");
            let Some(data) = decode(&action.value) else {
                model.set("studio:status", "Invalid preview data");
                return true;
            };
            if let Some((font, items)) = data.split_first() {
                model.set("studio:preview_font", *font);
                model.set("studio:glyph_count", (items.len() / 3).to_string());
                model.set("studio:index", "0");
                for (i, [name, code, image]) in items.as_chunks::<3>().0.iter().enumerate() {
                    for (key, value) in [("name", name), ("code", code), ("image", image)] {
                        model.set(glyph_key(i, key), *value);
                    }
                }
                model.set("studio:status", format!("{} glyphs ready", items.len() / 3));
            }
        }
        (EXPORT_TASK, ActionKind::TaskSucceeded) if crate::mobile_gallery::is_mobile(model) => {
            model.set("studio:busy", "no");
            if let Some(paths) = decode(&action.value) {
                commands.push(WindowCommand::ExportDocuments {
                    action: EXPORT_DOCUMENTS,
                    paths: paths.into_iter().map(str::to_owned).collect(),
                });
                model.set(
                    "studio:status",
                    "Choose where to save the font and bindings",
                );
            }
        }
        (EXPORT_DOCUMENTS, ActionKind::FilesSelected) => {
            model.set("studio:status", "Saved font and Rust bindings");
        }
        (EXPORT_TASK, ActionKind::TaskSucceeded)
        | (
            BUILD_TASK | EXPORT_TASK | ADD | BASE | EXPORT | EXPORT_DOCUMENTS,
            ActionKind::TaskFailed,
        ) => {
            model.set("studio:busy", "no");
            model.set("studio:status", &action.value);
        }
        _ => return false,
    }
    true
}

pub fn encode(items: impl IntoIterator<Item = String>) -> String {
    use std::fmt::Write;
    let mut output = String::new();
    for item in items {
        write!(output, "{}:{item}", item.len()).unwrap();
    }
    output
}
fn decode(mut data: &str) -> Option<Vec<&str>> {
    let mut items = Vec::new();
    while !data.is_empty() {
        let (size, body) = data.split_once(':')?;
        let (item, rest) = body.split_at_checked(size.parse().ok()?)?;
        items.push(item);
        data = rest;
    }
    Some(items)
}
