use ffcrate::{
    Action, ActionKind, Align, Basis, BuiltinIcon, Color, ColorRole, Dialog, Edges, GlobalId, Hero,
    ImageFit, Model, Node, ScrollbarVisibility,
};

use crate::{card, catalog::StoryView, icon_button, label};

const OPEN: u64 = 71_400;
const CLOSE: u64 = 71_401;
const GALLERY: u64 = 71_410;
const MEDIA: [(&str, &str, f32, f32); 5] = [
    ("Press overview", "image", 275.0, 126.0),
    ("Folded F", "brand", 162.0, 126.0),
    ("Press close-up", "image", 184.0, 174.0),
    ("FFCrate mark", "brand", 138.0, 104.0),
    ("Wide press detail", "image", 290.0, 94.0),
];

fn selection(window: u64) -> String {
    format!("hero-image:{window}")
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let selected = cx
        .model
        .get(&selection(cx.view.window))
        .parse::<usize>()
        .ok();
    let thumbnails = MEDIA
        .into_iter()
        .enumerate()
        .map(|(index, (title, asset, width, height))| {
            let key = GALLERY + 10 + index as u64;
            let image = if selected == Some(index) {
                Node::spacer().width(width).height(height)
            } else {
                Hero::new(GlobalId::new(key)).source(
                    Node::picture()
                        .src(cx.model.get(asset))
                        .accessible_name(title)
                        .width(width)
                        .height(height)
                        .fit(ImageFit::Cover)
                        .radius(9.0),
                )
            };
            Node::column()
                .gap(5.0)
                .child(
                    Node::pressable()
                        .key(key + 40)
                        .action(OPEN)
                        .action_item(index as u64)
                        .accessible_name(format!("Open {title}"))
                        .width(width)
                        .height(height)
                        .clip_children()
                        .radius(9.0)
                        .child(image),
                )
                .child(label(title, 12.0, ColorRole::Secondary))
        });
    let gallery = card(
        "Image viewer",
        "Open an image and press Escape or Close to return to the thumbnail.",
        Node::scroll_view()
            .key(GALLERY)
            .height(355.0)
            .content_padding(Edges::all(14.0))
            .background_role(ColorRole::Field)
            .radius(9.0)
            .scrollbar(ScrollbarVisibility::Always)
            .child(Node::column().gap(14.0).children(thumbnails)),
    );
    let mut views = vec![gallery];
    if let Some(index) = selected
        && let Some(&(title, asset, _, _)) = MEDIA.get(index)
    {
        let full = Hero::new(GlobalId::new(GALLERY + 10 + index as u64)).destination(
            Node::picture()
                .src(cx.model.get(asset))
                .accessible_name(title)
                .fit(ImageFit::Contain)
                .flex(1.0)
                .flex_basis(Basis::Pixels(0.0)),
        );
        let panel = Node::column()
            .background(Color::hex(0x0d1118))
            .padding(15.0)
            .gap(10.0)
            .child(
                Node::row()
                    .align(Align::Center)
                    .gap(10.0)
                    .child(
                        Node::label()
                            .text(title)
                            .color(Color::WHITE)
                            .font_size(16.0)
                            .bold(true)
                            .flex(1.0),
                    )
                    .child(icon_button("Close image", CLOSE, BuiltinIcon::Close)),
            )
            .child(full);
        views.push(
            Dialog::cover(GlobalId::new(GALLERY + 1), title, panel)
                .on_dismiss(CLOSE)
                .into(),
        );
    }
    views
}

pub(crate) fn update(model: &mut Model, action: &Action) -> bool {
    let key = selection(action.window);
    match (action.kind, action.id, action.item) {
        (ActionKind::ItemPress, OPEN, Some(index)) if index < MEDIA.len() as u64 => {
            model.set(key, index.to_string())
        }
        (ActionKind::Press, CLOSE, _) => model.set(key, ""),
        _ => return false,
    }
    true
}
