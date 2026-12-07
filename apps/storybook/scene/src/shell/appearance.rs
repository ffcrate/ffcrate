use ffcrate::{
    Align, Animate, BuiltinIcon, Button, ButtonSize, ButtonVariant, IconSize, Model, Node, Theme,
    Transition, classes,
};

use crate::{Background, Muted, Positive, Sidebar, Text};

#[path = "appearance/control_icons.rs"]
mod control_icons;
#[path = "appearance/nav_icons.rs"]
mod nav_icons;
pub use control_icons::ControlIcon;
pub use nav_icons::NavIcon;

pub const TOGGLE_THEME: u64 = 184;
pub const TOGGLE_SIDEBAR: u64 = 185;
pub const PREVIOUS: u64 = 186;
pub const NEXT: u64 = 187;

pub const SIDEBAR_WIDTH: f32 = 216.0;
pub const SIDEBAR_TRANSITION: Transition = Transition::new(Animate::Width, 200);

pub fn title_bar(
    model: &Model,
    window: u64,
    page: usize,
    page_count: usize,
    sidebar_width: f32,
) -> Node {
    fn control(id: u64, name: &str, icon: impl Into<Node>, enabled: bool) -> Node {
        Node::from(
            Button::icon(1250 + id, id, name, icon)
                .size(ButtonSize::S)
                .variant(ButtonVariant::Ghost)
                .enabled(enabled),
        )
        .height(28.0)
        .width(28.0)
    }
    let light = theme(model) == Theme::Light;
    let theme = Node::pressable()
        .key(1250 + TOGGLE_THEME)
        .action(TOGGLE_THEME)
        .height(28.0)
        .padding_xy(9.0, 0.0)
        .gap(7.0)
        .radius(7.0)
        .classes(classes!("ripple bg-control hover:bg-control-hover"))
        .child(
            Node::icon(if light {
                ControlIcon::Moon
            } else {
                ControlIcon::Sun
            })
            .color_role(Muted)
            .font_size(13.0),
        )
        .child(
            Node::label()
                .color_role(Text)
                .font_size(12.0)
                .text(if light { "Dark theme" } else { "Light theme" }),
        );
    let row = if cfg!(target_os = "windows") {
        Node::row()
            .padding_xy(16.0, 0.0)
            .gap(9.0)
            .align(Align::Center)
    } else {
        Node::title_bar()
    };
    let header = row
        .child(Node::spacer().width(9.0))
        .child(control(
            TOGGLE_SIDEBAR,
            if sidebar_width > 0.0 {
                "Hide sidebar"
            } else {
                "Show sidebar"
            },
            Node::icon(NavIcon::Sidebar).icon_size(IconSize::S),
            true,
        ))
        .child(
            Node::spacer()
                .key(1964)
                .width(if sidebar_width > 0.0 { 73.0 } else { 12.0 })
                .transition(SIDEBAR_TRANSITION),
        )
        .child(control(
            PREVIOUS,
            "Previous story",
            BuiltinIcon::ChevronLeft,
            page > 0,
        ))
        .child(control(
            NEXT,
            "Next story",
            BuiltinIcon::ChevronRight,
            page + 1 < page_count,
        ))
        .child(Node::spacer().flex(1.0))
        .child(
            Node::picture()
                .src(model.get("brand"))
                .width(25.0)
                .height(25.0),
        )
        .child(
            Node::label()
                .text("FFCrate Storybook")
                .color_role(Text)
                .font_size(12.0)
                .bold(true),
        )
        .child(Node::spacer().flex(1.0))
        .child(theme);
    let header = if cfg!(target_os = "windows") {
        Node::windows_title_bar_with_placement(header, model.window_placement(window)).height(44.0)
    } else {
        header
    };
    Node::stack()
        .height(44.0)
        .background_role(Background)
        .child(
            Node::column()
                .key(1961)
                .width(sidebar_width)
                .background_role(Sidebar)
                .transition(SIDEBAR_TRANSITION),
        )
        .child(header)
}

pub(crate) fn checkmark() -> Node {
    Node::icon(ControlIcon::Checkmark)
        .color_role(Positive)
        .font_size(19.0)
}

pub fn apply(node: Node, model: &Model) -> Node {
    node.theme(theme(model))
}

pub(crate) fn theme(model: &Model) -> Theme {
    if model.get("appearance") == "light" {
        Theme::Light
    } else {
        Theme::Dark
    }
}
