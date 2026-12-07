use crate::{Border, ColorRole, Field, Model, Node, Secondary, Surface, Text, classes};

pub(super) fn label(value: impl Into<String>, size: f32, color: ColorRole) -> Node {
    Node::label().text(value).font_size(size).color_role(color)
}

pub(super) fn title(value: impl Into<String>, size: f32) -> Node {
    label(value, size, Text).bold(true)
}

pub(super) fn caption(value: impl Into<String>) -> Node {
    label(value, 13.0, Secondary).wrap(true)
}

pub(super) fn button(value: &str, id: u64, primary: bool) -> Node {
    let node = Node::pressable()
        .key(2000 + id)
        .action(id)
        .height(39.0)
        .padding_xy(13.0, 9.0)
        .radius(7.0)
        .classes(classes!("ripple"));
    if primary {
        node.classes(classes!("bg-accent hover:bg-accent-hover"))
            .child(
                Node::label()
                    .text(value)
                    .font_size(13.0)
                    .bold(true)
                    .classes(classes!("text-on-accent")),
            )
    } else {
        node.classes(classes!("bg-control hover:bg-control-hover"))
            .child(label(value, 13.0, Text).bold(true))
    }
}

pub(super) fn icon_button(name: &str, id: u64, icon: ffcrate::BuiltinIcon) -> Node {
    ffcrate::Button::icon(2000 + id, id, name, icon)
        .size(ffcrate::ButtonSize::L)
        .into()
}

pub(super) fn labeled_icon_button(
    name: &str,
    id: u64,
    icon: ffcrate::BuiltinIcon,
    primary: bool,
) -> Node {
    use ffcrate::{Button, ButtonSize, ButtonVariant};
    Button::new(2000 + id, id, name)
        .size(ButtonSize::L)
        .variant(if primary {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Secondary
        })
        .trailing(icon)
        .into()
}

pub(super) fn card(name: &str, subtitle: &str, content: Node) -> Node {
    Node::column()
        .padding(18.0)
        .gap(10.0)
        .radius(13.0)
        .background_role(Surface)
        .border_role(Border)
        .child(title(name, 17.0))
        .child(caption(subtitle))
        .child(content)
}

pub(super) fn field(value: &str, hint: &str, key: u64, action: u64, multi: bool) -> Node {
    let field = if multi {
        Node::text_area()
    } else {
        Node::input()
    };
    field
        .key(key)
        .action(action)
        .text(value)
        .placeholder(hint)
        .background_role(Field)
        .border_role(Border)
        .radius(7.0)
        .color_role(Text)
        .font_size(14.0)
}

pub(super) fn field_key(window: u64, id: u64) -> String {
    format!("field:{window}:{id}")
}
pub(super) fn page_key(window: u64) -> String {
    format!("page:{window}")
}

pub(super) fn selected_page(model: &Model, window: u64, count: usize) -> usize {
    (model.number(&page_key(window)).max(0) as usize).min(count.saturating_sub(1))
}
