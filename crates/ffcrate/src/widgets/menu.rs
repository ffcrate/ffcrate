use alloc::{string::String, vec::Vec};

use crate::Color;

/// An FFCrate-drawn menu attached to any node. Actions are delivered to the scene.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextMenu {
    pub(crate) items: Vec<MenuItem>,
    pub(crate) style: Option<MenuStyle>,
    pub(crate) preview: Option<MenuPreview>,
    pub(crate) open: u64,
}

impl ContextMenu {
    pub fn new(items: impl IntoIterator<Item = MenuItem>) -> Self {
        Self {
            items: items.into_iter().collect(),
            style: None,
            preview: None,
            open: 0,
        }
    }

    /// Request scene-owned context controls instead of drawing a list of items.
    /// The native renderer emits `MenuSelect` with the pointer in `Action::position`.
    pub fn custom(action: u64) -> Self {
        Self {
            open: action,
            ..Self::new([])
        }
    }

    pub fn style(mut self, style: MenuStyle) -> Self {
        self.style = Some(style);
        self
    }

    /// Lift the mounted source view. Blur is opt-in through `MenuPreview::blur`.
    pub fn preview(mut self, options: MenuPreview) -> Self {
        self.preview = Some(options);
        self
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.open == 0
            && self.items.is_empty()
            && self
                .preview
                .as_ref()
                .is_none_or(|options| options.reactions.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuPreview {
    pub(crate) blur: f32,
    pub(crate) hold_ms: u32,
    pub(crate) reactions: Vec<MenuReaction>,
}

impl Default for MenuPreview {
    fn default() -> Self {
        Self {
            blur: 0.0,
            hold_ms: 480,
            reactions: Vec::new(),
        }
    }
}

impl MenuPreview {
    pub fn blur(mut self, radius: f32) -> Self {
        if radius.is_finite() {
            self.blur = radius.clamp(0.0, 40.0);
        }
        self
    }
    pub fn hold_ms(mut self, milliseconds: u32) -> Self {
        self.hold_ms = milliseconds.clamp(200, 2000);
        self
    }
    pub fn reactions(mut self, reactions: impl IntoIterator<Item = MenuReaction>) -> Self {
        self.reactions = reactions
            .into_iter()
            .filter(|reaction| reaction.action != 0)
            .take(24)
            .collect();
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuReaction {
    pub(crate) emoji: String,
    pub(crate) label: String,
    pub(crate) action: u64,
}

impl MenuReaction {
    pub fn new(emoji: impl Into<String>, label: impl Into<String>, action: u64) -> Self {
        Self {
            emoji: emoji.into(),
            label: label.into(),
            action,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub(crate) label: String,
    pub(crate) action: u64,
    pub(crate) enabled: bool,
    pub(crate) separator: bool,
    pub(crate) children: Vec<MenuItem>,
}

impl MenuItem {
    pub fn action(label: impl Into<String>, action: u64) -> Self {
        Self {
            label: label.into(),
            action,
            enabled: true,
            separator: false,
            children: Vec::new(),
        }
    }

    pub fn submenu(label: impl Into<String>, children: impl IntoIterator<Item = Self>) -> Self {
        Self {
            children: children.into_iter().collect(),
            ..Self::action(label, 0)
        }
    }

    pub fn separator() -> Self {
        Self {
            separator: true,
            enabled: false,
            ..Self::action("", 0)
        }
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled && !self.separator;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuStyle {
    pub background: Color,
    pub foreground: Color,
    pub disabled: Color,
    pub highlight: Color,
    pub border: Color,
    pub font: String,
    pub font_size: f32,
    pub min_width: f32,
    pub row_height: f32,
    pub radius: f32,
}

impl Default for MenuStyle {
    fn default() -> Self {
        Self::for_theme(crate::Theme::Dark)
    }
}

impl MenuStyle {
    pub fn for_theme(theme: crate::Theme) -> Self {
        use crate::ColorRole;
        Self {
            background: ColorRole::Surface.resolve(theme),
            foreground: ColorRole::Text.resolve(theme),
            disabled: ColorRole::Muted.resolve(theme),
            highlight: ColorRole::Selection.resolve(theme),
            border: ColorRole::Border.resolve(theme),
            font: String::new(),
            font_size: 14.0,
            min_width: 160.0,
            row_height: 32.0,
            radius: 9.0,
        }
    }
}
