use ffcrate::{
    Accordion, AccordionItem, Action, ActionKind, Align, BuiltinIcon, ButtonSize, ButtonVariant,
    ColorRole, Disclosure, Field, FileDialog, FileDropZone, FilePreview, FlexWrap, GroupWidth,
    IconSize, Label, LabelSize, LabelTone, LabelVariant, Model, Node, PhotoPicker, PinInput,
    SegmentedOption, SegmentedRadioGroup, SelectedFile, Semantic, Tab, Tabs, TabsWidth,
    WindowCommand, view,
};

use crate::{caption, card, catalog::StoryView, title};

const QUERY: u64 = 251_000;
const SEARCH: u64 = 251_001;
const CLEAR_QUERY: u64 = 251_002;
const SCOPE: u64 = 251_003;
const PIN: u64 = 251_004;
const SECRET_PIN: u64 = 251_005;
const SPOILER: u64 = 251_006;
const RELEASE: u64 = 251_007;
const ARCHIVE: u64 = 251_008;
const RELEASE_NOTE: u64 = 251_009;
const FIXED_TABS: u64 = 251_010;
const SCROLL_TABS: u64 = 251_011;
const DISMISS_FILTER: u64 = 251_012;
const FILES: u64 = 251_013;
const REMOVE_FILE: u64 = 251_014;
const COPY_ORDER: u64 = 251_015;
const SHOW_REVIEW: u64 = 251_016;
const PICK_DOCUMENTS: u64 = 251_017;
const PICK_PHOTOS: u64 = 251_018;
const EXAMPLE_ORDER: &str = "1042";
const MAX_PREVIEWS: usize = 12;

fn key(window: u64, name: &str) -> String {
    format!("widgets:{window}:{name}")
}

fn status(text: impl Into<String>) -> Node {
    Node::label()
        .semantic(Semantic::Status)
        .text(text)
        .font_size(13.0)
        .wrap(true)
        .color_role(ColorRole::Secondary)
}

pub(crate) fn controls(cx: &StoryView<'_>) -> Vec<Node> {
    let model = cx.model;
    let window = cx.view.window;
    let get = |name| model.get(&key(window, name));
    let number = |name| model.number(&key(window, name));
    let search = view! {
        <InputGroup label="Report search" width={GroupWidth::Fill}>
            {
            Field::new(251_020, QUERY, "Report name")
                .value(get("query"))
                .placeholder("Report name")
                .height(38.0)
                .control()
                .flex_grow(1.0)
                .flex_shrink(1.0)
            }
            <Button key={251_021} action={CLEAR_QUERY} label="Clear report name"
                    icon={BuiltinIcon::Close} size={ButtonSize::L}
                    variant={ButtonVariant::Ghost} enabled={!get("query").is_empty()}/>
            <Button key={251_022} action={SEARCH} label="Search"
                    leading={BuiltinIcon::Search} size={ButtonSize::L}
                    variant={ButtonVariant::Primary}/>
        </InputGroup>
    };
    let scope = SegmentedRadioGroup::new(
        251_030,
        SCOPE,
        "Report period",
        [
            SegmentedOption::new(251_031, 0, "Today"),
            SegmentedOption::new(251_032, 1, "This week"),
            SegmentedOption::new(251_033, 2, "This month"),
            SegmentedOption::new(251_034, 3, "Archived").enabled(false),
        ],
    )
    .selected(number("scope") as u64)
    .width(GroupWidth::Fill);
    let last_search = get("query-result");
    let search = Node::column()
        .gap(9.0)
        .child(search)
        .child(scope)
        .child(status(if last_search.is_empty() {
            "Ready to search"
        } else {
            last_search
        }));
    let pin = Node::column()
        .gap(8.0)
        .child(title("Verification code", 13.0))
        .child(PinInput::new(251_041, PIN, "Verification code", 6).value(get("pin")))
        .child(status(if get("pin").len() == 6 {
            "Verification code complete"
        } else {
            "Enter or paste six digits."
        }))
        .child(title("Private PIN", 13.0))
        .child(
            PinInput::new(251_042, SECRET_PIN, "Private PIN", 4)
                .masked(true)
                .value(get("secret")),
        );
    let spoiler = Disclosure::new(
        251_051,
        251_052,
        SPOILER,
        "Advanced filters",
        caption("Include completed tasks and compare with the previous week."),
    )
    .open(get("spoiler") == "open");
    let accordion = Accordion::new(
        "Report settings",
        [
            AccordionItem::new(
                251_053,
                251_054,
                RELEASE,
                "Release notes",
                Field::new(251_055, RELEASE_NOTE, "Note")
                    .value(get("release-note"))
                    .placeholder("Keep this draft while the section is closed"),
            )
            .open(get("expanded") == "release"),
            AccordionItem::new(
                251_056,
                251_057,
                ARCHIVE,
                "Archive settings",
                caption("Completed tasks stay visible until the project is archived."),
            )
            .open(get("expanded") == "archive"),
        ],
    );
    let fixed = Tabs::new(
        251_060,
        FIXED_TABS,
        "Fixed width tabs",
        [
            Tab::new(
                251_061,
                251_062,
                0,
                "Overview",
                caption("Completed tasks by project."),
            ),
            Tab::new(
                251_063,
                251_064,
                1,
                "Materials",
                caption("Paper, ink and packaging stock."),
            ),
            Tab::new(
                251_065,
                251_066,
                2,
                "Open issues",
                caption("Open issues grouped by category."),
            ),
        ],
    )
    .selected(number("fixed-tab") as u64);
    let scroll = Tabs::new(
        251_070,
        SCROLL_TABS,
        "Scrolling tabs",
        [
            ("Open tasks", "Tasks that are ready to start."),
            ("Equipment availability", "Projects grouped by workspace."),
            ("Unplanned maintenance", "Items waiting for a reviewer."),
            (
                "Material consumption",
                "Recorded material usage by work centre.",
            ),
            (
                "Quality and rejects",
                "Rejected pieces and inspection results.",
            ),
            ("Completed tasks", "Items ready to archive."),
            ("Delivery and logistics", "Shipment and dispatch status."),
            ("Project archive", "Previously published summaries."),
            (
                "Health and safety records",
                "Checklist items confirmed during review.",
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (name, text))| {
            let key = 251_071 + index as u64 * 2;
            Tab::new(key, key + 1, index as u64, name, caption(text)).enabled(index != 2)
        }),
    )
    .selected(number("scroll-tab") as u64)
    .width(TabsWidth::Scroll);
    vec![
        card(
            "Joined form controls",
            "Mix buttons and fields on one line, or use a single-choice group.",
            search,
        ),
        card(
            "PIN input",
            "The code supports paste, selection and leading zeroes.",
            pin,
        ),
        card(
            "Spoiler and accordion",
            "Expand the panels to reveal their contents.",
            Node::column().gap(10.0).child(spoiler).child(accordion),
        ),
        card(
            "Tabs",
            "The first strip shares its width. Scroll the second strip or use the arrow keys.",
            Node::column().gap(12.0).child(fixed).child(scroll),
        ),
        card(
            "Pill labels",
            "Display status and values, or add an action such as copying an order number.",
            label_examples(model, window),
        ),
    ]
}

fn label_examples(model: &Model, window: u64) -> Node {
    use LabelTone::*;
    let row = || {
        Node::row()
            .align(Align::Center)
            .flex_wrap(FlexWrap::Wrap)
            .gap(8.0)
    };
    let tones = row().children(
        [
            ("Draft", Neutral),
            ("In progress", Info),
            ("Published", Success),
            ("Review due", Warning),
            ("Blocked", Danger),
            ("Calibration", Utility),
            ("Unassigned", Unknown),
            ("Priority", Accent),
        ]
        .map(|(text, tone)| Label::new(text).tone(tone).bullet(true).into()),
    );
    let styles = row().children(
        [
            ("Soft", LabelVariant::Soft),
            ("Outline", LabelVariant::Outline),
            ("Solid", LabelVariant::Solid),
            ("Plain", LabelVariant::Plain),
        ]
        .map(|(text, variant)| Label::new(text).tone(Info).variant(variant).into()),
    );
    let sizes = row().children(
        [
            ("XXS", LabelSize::Xxs),
            ("XS", LabelSize::Xs),
            ("S", LabelSize::S),
            ("M", LabelSize::M),
        ]
        .map(|(text, size)| Label::new(text).tone(Accent).size(size).into()),
    );
    let review = model.get(&key(window, "review")) == "open";
    let values = row()
        .child(Label::new("Workspace").value("Personal").tone(Unknown))
        .child(
            Label::new("Quality")
                .value("Passed")
                .tone(Success)
                .icon(BuiltinIcon::Check.render(IconSize::Xs)),
        );
    let mut actions = row()
        .child(view! {
            <Label text="Order" value={EXAMPLE_ORDER} tone={Utility}
                icon={BuiltinIcon::File.render(IconSize::Xs)}
                trailing_action={(251_096, COPY_ORDER, "Copy order number", BuiltinIcon::Copy)}/>
        })
        .child(view! {
            <Label text="Review details" tone={Warning} icon={BuiltinIcon::Info.render(IconSize::Xs)}
                variant={if review { LabelVariant::Outline } else { LabelVariant::Soft }}
                on_press={(251_097, SHOW_REVIEW)}/>
        })
        .child(Label::new("Restricted").tone(Unknown).on_press(251_098, SHOW_REVIEW).enabled(false))
        .child(Label::new("Syncing").tone(Info).loading(true));
    if model.get(&key(window, "filter")) != "removed" {
        actions = actions.child(Label::new("Design").tone(Accent).dismiss(
            251_095,
            DISMISS_FILTER,
            "Remove Design filter",
        ));
    }
    Node::column()
        .gap(8.0)
        .child(title("Tones", 13.0))
        .child(tones)
        .child(title("Styles and sizes", 13.0))
        .child(styles)
        .child(sizes)
        .child(title("Values and actions", 13.0))
        .child(values)
        .child(actions)
        .children(review.then(|| status("The draft is ready for a second review.")))
}

pub(crate) fn files(cx: &StoryView<'_>) -> Vec<Node> {
    let window = cx.view.window;
    let state = cx.model.get(&key(window, "file-status"));
    let selected = (0..MAX_PREVIEWS).filter_map(|index| {
        let file = read_file(cx.model, window, index)?;
        let name = format!("Remove {}", file.name);
        let target = 251_200 + index as u64;
        let mut node = Node::from(FilePreview::new(file).remove(target, REMOVE_FILE, name));
        // Stable per-slot action IDs allow removal without changing the remaining previews.
        node = node.key(251_300 + index as u64);
        Some(node)
    });
    let label = if cx.platform == crate::catalog::Platform::Mobile {
        "Choose files"
    } else {
        "Drop files here or choose files"
    };
    let sample = SelectedFile::local("project-logo.png");
    vec![
        card(
            "Attachments",
            "Photos are shown as thumbnails. Other files show their name and type.",
            Node::column()
                .gap(8.0)
                .child(
                    FileDropZone::new(251_100, FILES, label)
                        .description("PNG, JPEG, WebP, PDF, CSV and TXT")
                        .extensions(&["png", "jpg", "jpeg", "webp", "pdf", "csv", "txt"])
                        .multiple(true),
                )
                .child(Node::row().gap(8.0).child(view! {
                    <Button key={251_101} action={PICK_DOCUMENTS} label="Choose documents" />
                }).child(view! {
                    <Button key={251_102} action={PICK_PHOTOS} label="Choose photos" />
                }))
                .child(status(if state.is_empty() {
                    "No files selected"
                } else {
                    state
                }))
                .children(selected),
        ),
        card(
            "Preview examples",
            "Compare a photo and a document.",
            Node::column().gap(6.0).children([
                FilePreview::new(sample)
                    .thumbnail(cx.model.get("brand"))
                    .into(),
                FilePreview::new(SelectedFile {
                    size: Some(6_144),
                    ..SelectedFile::local("activity.csv")
                })
                .into(),
            ]),
        ),
    ]
}

fn read_file(model: &Model, window: u64, index: usize) -> Option<SelectedFile> {
    let get = |field| model.get(&key(window, &format!("file-{index}-{field}")));
    let source = get("source");
    (!source.is_empty()).then(|| SelectedFile {
        name: get("name").into(),
        source: source.into(),
        media_type: (!get("type").is_empty()).then(|| get("type").into()),
        size: get("size").parse().ok(),
    })
}

fn store_files(model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
    let window = action.window;
    let incoming = action.selected_files();
    let slots: Vec<_> = (0..MAX_PREVIEWS)
        .filter(|&index| read_file(model, window, index).is_none())
        .collect();
    let original_count = incoming.len();
    let count = original_count.min(slots.len());
    for (offset, file) in incoming.into_iter().enumerate() {
        let Some(&index) = slots.get(offset) else {
            commands.extend(file.release());
            continue;
        };
        for (field, data) in [
            ("source", file.source),
            ("name", file.name),
            ("type", file.media_type.unwrap_or_default()),
            (
                "size",
                file.size.map(|size| size.to_string()).unwrap_or_default(),
            ),
        ] {
            model.set(key(window, &format!("file-{index}-{field}")), data);
        }
    }
    let added = if count == 1 {
        String::from("1 file added")
    } else {
        format!("{count} files added")
    };
    model.set(
        key(window, "file-status"),
        if count == original_count {
            added
        } else {
            format!("{added} · {MAX_PREVIEWS} preview limit")
        },
    );
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    let id = action.id;
    let name = |field: &str| key(action.window, field);
    match (id, action.kind) {
        (QUERY | PIN | SECRET_PIN | RELEASE_NOTE, ActionKind::Change) => {
            let field = match id {
                QUERY => "query",
                PIN => "pin",
                SECRET_PIN => "secret",
                _ => "release-note",
            };
            model.set(name(field), &action.value);
        }
        (SEARCH, ActionKind::Press) => {
            let query = model.get(&name("query")).trim();
            let scope = ["today", "this week", "this month"]
                [model.number(&name("scope")).clamp(0, 2) as usize];
            model.set(
                name("query-result"),
                if query.is_empty() {
                    format!("Showing all reports for {scope}")
                } else {
                    format!("Searching reports for “{query}” · {scope}")
                },
            );
        }
        (CLEAR_QUERY, ActionKind::Press) => model.set(name("query"), ""),
        (SCOPE | FIXED_TABS | SCROLL_TABS, ActionKind::ItemPress) => {
            let field = match id {
                SCOPE => "scope",
                FIXED_TABS => "fixed-tab",
                _ => "scroll-tab",
            };
            if let Some(item) = action.item {
                model.set(name(field), item.to_string());
            }
        }
        (SPOILER | RELEASE | ARCHIVE, ActionKind::Press) => {
            let (field, target) = match id {
                SPOILER => ("spoiler", "open"),
                RELEASE => ("expanded", "release"),
                _ => ("expanded", "archive"),
            };
            let next = if model.get(&name(field)) == target {
                ""
            } else {
                target
            };
            model.set(name(field), next);
        }
        (DISMISS_FILTER, ActionKind::Press) => model.set(name("filter"), "removed"),
        (COPY_ORDER, ActionKind::Press) => {
            commands.push(WindowCommand::CopyText(EXAMPLE_ORDER.into()))
        }
        (SHOW_REVIEW, ActionKind::Press) => {
            let field = name("review");
            let next = if model.get(&field) == "open" {
                ""
            } else {
                "open"
            };
            model.set(field, next);
        }
        (PICK_DOCUMENTS, ActionKind::Press) => commands.push(WindowCommand::ChooseFiles {
            action: FILES,
            dialog: FileDialog::open("Choose documents", &["pdf", "csv", "txt"]).multiple(true),
        }),
        (PICK_PHOTOS, ActionKind::Press) => commands.push(WindowCommand::ChoosePhotos {
            action: FILES,
            picker: PhotoPicker::new("Choose photos").limit(4),
        }),
        (FILES, ActionKind::FilesSelected) => store_files(model, action, commands),
        (FILES, ActionKind::FilesCancelled) => {
            model.set(name("file-status"), "Selection cancelled")
        }
        (FILES, ActionKind::TaskFailed) => model.set(name("file-status"), &action.value),
        (REMOVE_FILE, ActionKind::Press)
            if (251_200..251_200 + MAX_PREVIEWS as u64).contains(&action.target) =>
        {
            let index = (action.target - 251_200) as usize;
            if let Some(file) = read_file(model, action.window, index) {
                commands.extend(file.release());
                model.set(name(&format!("file-{index}-source")), "");
                model.set(name("file-status"), format!("Removed {}", file.name));
            }
        }
        _ => return false,
    }
    true
}
