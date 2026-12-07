use ffcrate::{
    Action, ActionKind, Model, Node, RichCommand, RichDocument, Track, View, WindowCommand,
};

use crate::{Border, Field, Positive, Text, button, card, label, labeled_icon_button};

const SOURCE: u64 = 450;
const DOCUMENT: u64 = 451;
const IMPORT: u64 = 452;
const EXPORT: u64 = 453;
const COPY: u64 = 454;
const RESET: u64 = 455;

const SAMPLE: &str = r#"# Project draft

**Project Atlas** is ready for *review*.

- Check the stock by the feeder.
- Review the [setup guide](https://example.com/setup).

> Keep the sample with the order.

![Print sample](sample.png)

Record the `draft_id` in the activity log.
"#;

fn key(window: u64, name: &str) -> String {
    format!("markdown:{window}:{name}")
}

fn state<'a>(model: &'a Model, window: u64, name: &str, initial: &'a str) -> &'a str {
    if model.get(&key(window, &format!("{name}:edited"))) == "yes" {
        model.get(&key(window, name))
    } else {
        initial
    }
}

fn set(model: &mut Model, window: u64, name: &str, value: impl Into<String>) {
    model.set(key(window, name), value);
    model.set(key(window, &format!("{name}:edited")), "yes");
}

fn parse(model: &Model, source: &str) -> RichDocument {
    RichDocument::from_markdown_with_images(source, |destination| {
        (destination == "sample.png").then(|| model.get("image").to_owned())
    })
}

fn editor(target: u64, document: RichDocument) -> Node {
    Node::text_area()
        .key(target)
        .action(target)
        .height(365.0)
        .padding(12.0)
        .font_size(14.0)
        .color_role(Text)
        .background_role(Field)
        .border_role(Border)
        .radius(8.0)
        .document(document)
}

pub(crate) fn page(model: &Model, view: &View) -> Vec<Node> {
    let font = if cfg!(target_os = "macos") {
        "Menlo"
    } else {
        "Consolas"
    };
    let source = state(model, view.window, "source", SAMPLE);
    vec![
        Node::row().gap(8.0).children([
            labeled_icon_button("Import", IMPORT, ffcrate::BuiltinIcon::ArrowRight, true),
            labeled_icon_button("Export", EXPORT, ffcrate::BuiltinIcon::ArrowLeft, false),
            button("Copy Markdown", COPY, false),
            button("Load example", RESET, false),
        ]),
        Node::grid()
            .gap(12.0)
            .columns([Track::Fr(1.0), Track::Fr(1.0)])
            .children([
                card(
                    "Markdown source",
                    "Paste or edit Markdown, then import it.",
                    editor(SOURCE, RichDocument::new().text(source)).font(font),
                ),
                card(
                    "RichDocument",
                    "Edit the rich text, then export or copy its Markdown.",
                    editor(DOCUMENT, parse(model, SAMPLE)),
                ),
            ]),
        label(model.get(&key(view.window, "status")), 13.0, Positive),
    ]
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    let window = action.window;
    match (action.id, action.kind) {
        (SOURCE, ActionKind::Change) => set(model, window, "source", &action.value),
        (DOCUMENT, ActionKind::Change) => {
            if let Some(change) = &action.rich {
                set(model, window, "export", change.document.to_markdown());
            }
        }
        (IMPORT | EXPORT | COPY | RESET, ActionKind::Press) => {
            let replace = |target, document| WindowCommand::Edit {
                window,
                target,
                command: RichCommand::ReplaceDocument(document),
            };
            let default_export = parse(model, SAMPLE).to_markdown();
            let status = match action.id {
                IMPORT => {
                    let source = state(model, window, "source", SAMPLE);
                    commands.push(replace(DOCUMENT, parse(model, source)));
                    "Imported from Markdown"
                }
                EXPORT | COPY => {
                    let markdown = state(model, window, "export", &default_export);
                    if action.id == EXPORT {
                        commands.push(replace(SOURCE, RichDocument::new().text(markdown)));
                        "Exported to the source editor"
                    } else {
                        commands.push(WindowCommand::CopyText(markdown.into()));
                        "Markdown copied"
                    }
                }
                RESET => {
                    commands.push(replace(SOURCE, RichDocument::new().text(SAMPLE)));
                    commands.push(replace(DOCUMENT, parse(model, SAMPLE)));
                    "Example restored"
                }
                _ => unreachable!(),
            };
            model.set(key(window, "status"), status);
        }
        _ => return false,
    }
    true
}
