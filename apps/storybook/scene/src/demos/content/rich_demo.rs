use ffcrate::{
    Action, Align, BuiltinIcon, Color, ColorRole, ImageCrop, ImageFit, InlineImage, Model, Node,
    RichCommand, RichDocument, Size, TextStyle, View, WindowCommand,
};

use crate::{
    Accent, Border, Field, Muted, Positive, Surface, Text, button, caption, icon_button, label,
    labeled_icon_button, title,
};

const SINGLE: u64 = 740;
const MULTI: u64 = 741;
const EDITOR: u64 = 60;
const BOLD: u64 = 61;
const ACCENT: u64 = 62;
const HIGHLIGHT: u64 = 63;
const SIZE_DOWN: u64 = 64;
const SIZE_UP: u64 = 65;
const ALL: u64 = 66;
const UNDO: u64 = 67;
const REDO: u64 = 68;
const INSERT_IMAGE: u64 = 69;
const INSERT_WIDGET: u64 = 70;
const WIDGET: u64 = 71;
const IMAGE_FIT: u64 = 72;
const W_DOWN: u64 = 73;
const W_UP: u64 = 74;
const H_DOWN: u64 = 75;
const H_UP: u64 = 76;
const ZOOM_IN: u64 = 77;
const ZOOM_OUT: u64 = 78;
const LEFT: u64 = 79;
const RIGHT: u64 = 80;
const UP: u64 = 81;
const DOWN: u64 = 82;
const RESET_CROP: u64 = 83;
const CLEAR: u64 = 84;
const CROP_NARROWER: u64 = 85;
const CROP_WIDER: u64 = 86;
const CROP_SHORTER: u64 = 87;
const CROP_TALLER: u64 = 88;
const CHIP_SIZE: Size = Size::new(95.0, 27.0);

fn state(window: u64, name: &str) -> String {
    format!("rich:{window}:{name}")
}

fn number(model: &Model, window: u64, name: &str, fallback: f32) -> f32 {
    model.get(&state(window, name)).parse().unwrap_or(fallback)
}

fn image(model: &Model, width: f32, height: f32) -> InlineImage {
    InlineImage::new(model.get("image"), Size::new(width, height))
        .fit(ImageFit::Cover)
        .alt("Project artwork")
}

fn widget() -> Node {
    Node::pressable()
        .action(WIDGET)
        .height(CHIP_SIZE.height)
        .padding_xy(9.0, 4.0)
        .radius(7.0)
        .background_role(ColorRole::PositiveSoft)
        .child(label("Open status", 12.0, Positive).bold(true))
}

fn panel() -> Node {
    Node::column()
        .gap(10.0)
        .padding(16.0)
        .background_role(Surface)
        .border_role(Border)
        .radius(12.0)
}

fn editor(doc: RichDocument, key: u64, multiline: bool) -> Node {
    let node = if multiline {
        Node::text_area()
    } else {
        Node::input()
    };
    node.key(key)
        .action(EDITOR)
        .document(doc)
        .color_role(Text)
        .padding(10.0)
        .height(if multiline { 128.0 } else { 74.0 })
        .placeholder("Type or paste content…")
        .background_role(Field)
        .border_role(Border)
        .radius(8.0)
}

pub(crate) fn page(model: &Model, view: &View) -> Vec<Node> {
    let strong = TextStyle {
        bold: Some(true),
        ..Default::default()
    };
    let heading = TextStyle {
        bold: Some(true),
        size: Some(20.0),
        ..Default::default()
    };
    let single = RichDocument::new()
        .text("Project ")
        .span("A42", strong)
        .text("    ")
        .image(image(model, 92.0, 49.0))
        .text("    Sample inspected");
    let multi = RichDocument::new()
        .span("Project note", heading)
        .text("\nReview ")
        .image(image(model, 136.0, 55.0))
        .text("  before closing the task.\n")
        .widget(widget(), CHIP_SIZE, "Open status")
        .text("   Widgets can run their own actions.");

    let active = if model.number(&state(view.window, "target")) == MULTI as i64 {
        "TextArea"
    } else {
        "Input"
    };
    let size = number(model, view.window, "font", 15.0);
    let toolbar = panel()
        .child(
            Node::row()
                .align(Align::Center)
                .gap(12.0)
                .child(title("Formatting", 16.0))
                .child(label(format!("{active} · {size:.0} px"), 12.0, Positive)),
        )
        .child(Node::row().gap(7.0).children([
            button("Select all", ALL, false),
            button("Bold", BOLD, false),
            button("Text color", ACCENT, false),
            button("Highlight", HIGHLIGHT, false),
            icon_button("Decrease text size", SIZE_DOWN, BuiltinIcon::Minus),
            icon_button("Increase text size", SIZE_UP, BuiltinIcon::Plus),
            button("Undo", UNDO, false),
            button("Redo", REDO, false),
        ]))
        .child(Node::row().gap(7.0).children([
            button("Insert image", INSERT_IMAGE, true),
            button("Insert widget", INSERT_WIDGET, false),
            button("Clear formats", CLEAR, false),
        ]));
    vec![
        toolbar,
        panel()
            .child(title("Single-line input", 16.0))
            .child(editor(single, SINGLE, false))
            .child(title("Multiline text area", 16.0))
            .child(editor(multi, MULTI, true))
            .child(label(
                model.get(&state(view.window, "widget_status")),
                12.0,
                Positive,
            )),
        image_controls(model, view.window),
    ]
}

fn image_controls(model: &Model, window: u64) -> Node {
    let fit = model.get(&state(window, "fit"));
    if fit.is_empty() {
        return panel().child(caption(
            "Click an inline picture to change its size, fit and crop.",
        ));
    }
    let w = number(model, window, "w", 92.0);
    let h = number(model, window, "h", 49.0);
    let x = number(model, window, "x", 0.0) * 100.0;
    let y = number(model, window, "y", 0.0) * 100.0;
    let cw = number(model, window, "cw", 1.0) * 100.0;
    let ch = number(model, window, "ch", 1.0) * 100.0;
    panel()
        .child(title("Selected image", 16.0))
        .child(label(format!("{w:.0} × {h:.0} px · {fit}"), 13.0, Positive))
        .child(
            Node::row().gap(7.0).children([
                labeled_icon_button("Width", W_DOWN, BuiltinIcon::Minus, false)
                    .accessible_name("Decrease width"),
                labeled_icon_button("Width", W_UP, BuiltinIcon::Plus, false)
                    .accessible_name("Increase width"),
                labeled_icon_button("Height", H_DOWN, BuiltinIcon::Minus, false)
                    .accessible_name("Decrease height"),
                labeled_icon_button("Height", H_UP, BuiltinIcon::Plus, false)
                    .accessible_name("Increase height"),
                button("Change fit", IMAGE_FIT, false),
            ]),
        )
        .child(label(
            format!("Crop window  ·  x {x:.0}%  y {y:.0}%  width {cw:.0}%  height {ch:.0}%"),
            12.0,
            Muted,
        ))
        .child(Node::row().gap(7.0).children([
            button("Zoom in", ZOOM_IN, false),
            button("Zoom out", ZOOM_OUT, false),
            icon_button("Move crop left", LEFT, BuiltinIcon::ArrowLeft),
            icon_button("Move crop up", UP, BuiltinIcon::ArrowUp),
            icon_button("Move crop down", DOWN, BuiltinIcon::ArrowDown),
            icon_button("Move crop right", RIGHT, BuiltinIcon::ArrowRight),
            button("Reset crop", RESET_CROP, false),
        ]))
        .child(
            Node::row().gap(7.0).children([
                labeled_icon_button("Crop width", CROP_NARROWER, BuiltinIcon::Minus, false)
                    .accessible_name("Decrease crop width"),
                labeled_icon_button("Crop width", CROP_WIDER, BuiltinIcon::Plus, false)
                    .accessible_name("Increase crop width"),
                labeled_icon_button("Crop height", CROP_SHORTER, BuiltinIcon::Minus, false)
                    .accessible_name("Decrease crop height"),
                labeled_icon_button("Crop height", CROP_TALLER, BuiltinIcon::Plus, false)
                    .accessible_name("Increase crop height"),
            ]),
        )
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    let window = action.window;
    let theme = crate::appearance::theme(model);
    let colors = |roles: [ColorRole; 3]| {
        let [first, second, third] = roles.map(|role| Some(role.resolve(theme)));
        [None, first, second, third]
    };
    let text_colors = colors([Accent, Positive, ColorRole::Info]);
    let highlights = colors([
        ColorRole::AccentSoft,
        ColorRole::PositiveSoft,
        ColorRole::Selection,
    ]);
    if action.id == EDITOR {
        if let Some(change) = &action.rich {
            model.set(state(window, "target"), action.target.to_string());
            model.set(
                state(window, "font"),
                change.style.size.unwrap_or(15.0).to_string(),
            );
            for (name, colors, color) in [
                ("accent", text_colors, change.style.color),
                ("highlight", highlights, change.style.highlight),
            ] {
                let index = colors
                    .iter()
                    .position(|preset| *preset == color)
                    .unwrap_or_default();
                model.set(state(window, name), index.to_string());
            }
            if let Some(image) = change.image() {
                let fit = match image.fit {
                    ImageFit::Contain => "Contain",
                    ImageFit::Cover => "Cover",
                    ImageFit::Stretch => "Stretch",
                    ImageFit::None => "Original size",
                    ImageFit::ScaleDown => "Scale down",
                };
                model.set(state(window, "fit"), fit);
                for (name, value) in [
                    ("w", image.size.width),
                    ("h", image.size.height),
                    ("x", image.crop.x),
                    ("y", image.crop.y),
                    ("cw", image.crop.width),
                    ("ch", image.crop.height),
                ] {
                    model.set(state(window, name), value.to_string());
                }
            } else {
                model.set(state(window, "fit"), "");
            }
        }
        return true;
    }
    if action.id == WIDGET {
        let counter = model.number(&state(window, "widget_presses")) + 1;
        model.set(state(window, "widget_presses"), counter.to_string());
        model.set(
            state(window, "widget_status"),
            format!("Inline widget activated {counter}×"),
        );
        return true;
    }
    let selected = model.number(&state(window, "target"));
    let target = if selected == MULTI as i64 {
        MULTI
    } else {
        SINGLE
    };
    let size = number(model, window, "font", 15.0);
    let img_w = number(model, window, "w", 92.0);
    let img_h = number(model, window, "h", 49.0);
    let next_color = |name, colors: [Option<Color>; 4]| {
        let current = model.number(&state(window, name)).max(0) as usize;
        colors[(current + 1) % colors.len()]
    };
    let command = match action.id {
        BOLD => RichCommand::ToggleBold,
        ACCENT => RichCommand::Color(next_color("accent", text_colors)),
        HIGHLIGHT => RichCommand::Highlight(next_color("highlight", highlights)),
        SIZE_DOWN => RichCommand::FontSize(size - 2.0),
        SIZE_UP => RichCommand::FontSize(size + 2.0),
        ALL => RichCommand::SelectAll,
        UNDO => RichCommand::Undo,
        REDO => RichCommand::Redo,
        INSERT_IMAGE => RichCommand::Insert(RichDocument::new().image(image(model, 105.0, 56.0))),
        INSERT_WIDGET => {
            RichCommand::Insert(RichDocument::new().widget(widget(), CHIP_SIZE, "Open status"))
        }
        CLEAR => RichCommand::ClearFormatting,
        IMAGE_FIT => RichCommand::ImageFit(match model.get(&state(window, "fit")) {
            "Contain" => ImageFit::Cover,
            "Cover" => ImageFit::Stretch,
            _ => ImageFit::Contain,
        }),
        W_DOWN => RichCommand::ImageSize(Size::new(img_w - 12.0, img_h)),
        W_UP => RichCommand::ImageSize(Size::new(img_w + 12.0, img_h)),
        H_DOWN => RichCommand::ImageSize(Size::new(img_w, img_h - 8.0)),
        H_UP => RichCommand::ImageSize(Size::new(img_w, img_h + 8.0)),
        RESET_CROP => RichCommand::ImageCrop(ImageCrop::FULL),
        ZOOM_IN..=DOWN | CROP_NARROWER..=CROP_TALLER => {
            RichCommand::ImageCrop(crop(model, window, action.id))
        }
        _ => return false,
    };
    commands.push(WindowCommand::Edit {
        window,
        target,
        command,
    });
    true
}

fn crop(model: &Model, window: u64, action: u64) -> ImageCrop {
    let mut x = number(model, window, "x", 0.0);
    let mut y = number(model, window, "y", 0.0);
    let mut w = number(model, window, "cw", 1.0);
    let mut h = number(model, window, "ch", 1.0);
    match action {
        LEFT => x -= w * 0.12,
        RIGHT => x += w * 0.12,
        UP => y -= h * 0.12,
        DOWN => y += h * 0.12,
        _ => {
            let (fx, fy) = match action {
                ZOOM_IN => (0.82, 0.82),
                ZOOM_OUT => (1.0 / 0.82, 1.0 / 0.82),
                CROP_NARROWER => (0.82, 1.0),
                CROP_WIDER => (1.0 / 0.82, 1.0),
                CROP_SHORTER => (1.0, 0.82),
                CROP_TALLER => (1.0, 1.0 / 0.82),
                _ => (1.0, 1.0),
            };
            let new_w = (w * fx).clamp(0.10, 1.0);
            let new_h = (h * fy).clamp(0.10, 1.0);
            x += (w - new_w) / 2.0;
            y += (h - new_h) / 2.0;
            w = new_w;
            h = new_h;
        }
    }
    ImageCrop::new(x.clamp(0.0, 1.0 - w), y.clamp(0.0, 1.0 - h), w, h)
}
