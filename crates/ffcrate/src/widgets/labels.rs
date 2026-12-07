use alloc::{format, string::String, vec::Vec};

use crate::{
    Align, BuiltinIcon, Button, ButtonSize, ButtonVariant, ColorRole, ColorToken, Distribution,
    Hue, IconSize, Node, ProgressRing, Property, Semantic, StyleRule, When, classes,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LabelTone {
    #[default]
    Neutral,
    Info,
    Success,
    Warning,
    Danger,
    Accent,
    Utility,
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LabelVariant {
    #[default]
    Soft,
    Outline,
    Solid,
    Plain,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LabelSize {
    Xxs,
    Xs,
    #[default]
    S,
    M,
}

impl LabelSize {
    fn metrics(self) -> (f32, f32, f32) {
        match self {
            Self::Xxs => (18.0, 10.0, 6.0),
            Self::Xs => (22.0, 11.0, 7.0),
            Self::S => (26.0, 12.0, 9.0),
            Self::M => (32.0, 13.0, 10.0),
        }
    }
}

struct LabelAction {
    key: u64,
    action: u64,
    name: String,
    icon: BuiltinIcon,
}

/// A compact pill for displaying a status, category, or applied filter.
pub struct Label {
    text: String,
    value: Option<String>,
    tone: LabelTone,
    variant: LabelVariant,
    size: LabelSize,
    bullet: bool,
    icon: Option<Node>,
    enabled: bool,
    loading: bool,
    press: Option<(u64, u64)>,
    trailing: Option<LabelAction>,
}

impl Label {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            value: None,
            tone: LabelTone::Neutral,
            variant: LabelVariant::Soft,
            size: LabelSize::default(),
            bullet: false,
            icon: None,
            enabled: true,
            loading: false,
            press: None,
            trailing: None,
        }
    }

    /// An optional value displayed next to the label's text.
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn tone(mut self, tone: LabelTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn variant(mut self, variant: LabelVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn size(mut self, size: LabelSize) -> Self {
        self.size = size;
        self
    }

    pub fn bullet(mut self, visible: bool) -> Self {
        self.bullet = visible;
        self
    }

    pub fn icon(mut self, icon: impl Into<Node>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Show an indeterminate indicator and suspend activation while work runs.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Let the label's text and leading icon activate a scene action.
    pub fn on_press(mut self, key: u64, action: u64) -> Self {
        self.press = Some((key, action));
        self
    }

    /// Add a separately focusable icon button with an accessible name.
    pub fn trailing_action(
        mut self,
        key: u64,
        action: u64,
        name: impl Into<String>,
        icon: BuiltinIcon,
    ) -> Self {
        self.trailing = Some(LabelAction {
            key,
            action,
            name: name.into(),
            icon,
        });
        self
    }

    pub fn dismiss(self, key: u64, action: u64, name: impl Into<String>) -> Self {
        self.trailing_action(key, action, name, BuiltinIcon::Close)
    }
}

impl From<Label> for Node {
    fn from(label: Label) -> Self {
        use ColorRole::*;
        let role = |color| [ColorToken::Role(color); 2];
        let shade =
            |hue, light, dark| [ColorToken::Shade(hue, light), ColorToken::Shade(hue, dark)];
        let (foreground, soft) = match label.tone {
            LabelTone::Neutral => (role(Text), role(Control)),
            LabelTone::Info => (role(Info), role(Selection)),
            LabelTone::Success => (role(Positive), role(PositiveSoft)),
            LabelTone::Warning => (shade(Hue::Amber, 900, 300), shade(Hue::Amber, 100, 950)),
            LabelTone::Danger => (role(Danger), shade(Hue::Red, 100, 950)),
            LabelTone::Accent => (role(Accent), role(AccentSoft)),
            LabelTone::Utility => (shade(Hue::Violet, 800, 300), shade(Hue::Violet, 100, 950)),
            LabelTone::Unknown => (role(Secondary), role(Field)),
        };
        let (height, font, padding) = label.size.metrics();
        let enabled = label.enabled && !label.loading;
        let mut main = label.press.map(|(key, action)| {
            Self::pressable()
                .key(key)
                .action(action)
                .enabled(enabled)
                .classes(classes!("hover:opacity-90 ripple"))
        });
        let pill = if label.trailing.is_some() {
            Self::row().semantic(Semantic::Group)
        } else {
            main.take()
                .unwrap_or_else(|| Self::row().semantic(Semantic::Inline))
        };
        let mut pill = pill
            .align(Align::Center)
            .align_self(Align::Start)
            .justify_content(Distribution::Center)
            .height(height)
            .padding_xy(if main.is_some() { 3.0 } else { padding }, 0.0)
            .gap(5.0)
            .radius(height / 2.0);
        if !label.enabled {
            pill = pill.opacity(0.58);
        }
        let text_color = match label.variant {
            LabelVariant::Soft => {
                pill = paint(pill, Property::Background, soft);
                foreground
            }
            LabelVariant::Outline => {
                pill = paint(pill, Property::Border, foreground);
                foreground
            }
            LabelVariant::Solid => {
                pill = paint(pill, Property::Background, foreground);
                role(OnAccent)
            }
            LabelVariant::Plain => foreground,
        };
        let mut content = Vec::new();
        if label.loading {
            let spinner = ProgressRing::new(0)
                .size(font)
                .stroke(1.5)
                .color(if label.variant == LabelVariant::Solid {
                    OnAccent
                } else {
                    Text
                })
                .label(label.text.clone());
            content.push(spinner.into());
        }
        if label.bullet {
            let side = if label.size == LabelSize::Xxs {
                4.0
            } else {
                6.0
            };
            let dot = Self::spacer().width(side).height(side).radius(side / 2.0);
            content.push(paint(dot, Property::Background, text_color));
        }
        if let Some(icon) = label.icon {
            content.push(paint(icon, Property::Foreground, text_color));
        }
        let text = |value, bold| {
            paint(
                Self::label().text(value).bold(bold).font_size(font),
                Property::Foreground,
                text_color,
            )
        };
        if let Some(value) = label.value {
            content.push(text(format!("{}:", label.text), false));
            content.push(text(value, true));
        } else {
            content.push(text(label.text, true));
        }
        pill = if let Some(main) = main {
            pill.child(
                main.height(height - 4.0)
                    .radius(height / 2.0)
                    .padding_xy(padding - 3.0, 0.0)
                    .gap(5.0)
                    .children(content),
            )
        } else {
            pill.children(content)
        };
        if let Some(trailing) = label.trailing {
            let side = (height - 4.0).min(22.0);
            let action = Self::from(
                Button::icon(
                    trailing.key,
                    trailing.action,
                    trailing.name,
                    trailing.icon.render(IconSize::Xs),
                )
                .size(ButtonSize::Xs)
                .enabled(enabled)
                .variant(if label.variant == LabelVariant::Solid {
                    ButtonVariant::Secondary
                } else {
                    ButtonVariant::Ghost
                }),
            )
            .width(side)
            .height(side)
            .radius(side / 2.0);
            pill = pill.child(action);
        }
        pill
    }
}

fn paint(node: Node, property: Property, [light, dark]: [ColorToken; 2]) -> Node {
    node.classes([
        StyleRule::paint(When::LIGHT, property, light),
        StyleRule::paint(When::DARK, property, dark),
    ])
}
