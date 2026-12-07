use alloc::{string::String, vec::Vec};

use super::{Choice, ChoiceKind, group_choices};
use crate::{
    Align, Button, ButtonSize, ButtonVariant, Color, ColorRole, ColorToken, Node, Property,
    Semantic, StyleRule, When, classes,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupWidth {
    #[default]
    Auto,
    Fill,
}

impl GroupWidth {
    fn alignment(self) -> Align {
        match self {
            Self::Auto => Align::Start,
            Self::Fill => Align::Stretch,
        }
    }
}

/// A joined row for arbitrary controls with a single outline and separators.
pub struct InputGroup {
    label: String,
    width: GroupWidth,
    children: Vec<Node>,
}

impl InputGroup {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            width: GroupWidth::Auto,
            children: Vec::new(),
        }
    }

    pub fn width(mut self, width: GroupWidth) -> Self {
        self.width = width;
        self
    }

    pub fn child(mut self, control: impl Into<Node>) -> Self {
        self.children.push(control.into());
        self
    }

    pub fn children(mut self, controls: impl IntoIterator<Item = Node>) -> Self {
        self.children.extend(controls);
        self
    }
}

impl From<InputGroup> for Node {
    fn from(group: InputGroup) -> Self {
        let mut node = Self::row()
            .semantic(Semantic::Group)
            .accessible_name(group.label)
            .align_self(group.width.alignment())
            .background_role(ColorRole::Field)
            .border_role(ColorRole::Border)
            .padding(1.0)
            .radius(8.0);
        node.clip_contents = true;
        for (index, child) in group.children.into_iter().enumerate() {
            if index != 0 {
                node = node.child(Self::spacer().width(1.0).background_role(ColorRole::Border));
            }
            let invalid = child.input_options.is_some_and(|input| input.invalid);
            let child = child.radius(0.0);
            let (child, border) = if invalid {
                (child, ColorToken::Role(ColorRole::Danger))
            } else {
                (
                    child.border(Color::TRANSPARENT),
                    ColorToken::Solid(Color::TRANSPARENT),
                )
            };
            // The shared frame indicates focus. An invalid field keeps its error border.
            node = node.child(child.classes([StyleRule::paint(
                When::FOCUS,
                Property::Border,
                border,
            )]));
        }
        node
    }
}

pub struct SegmentedOption {
    key: u64,
    value: u64,
    label: String,
    enabled: bool,
    icon: Option<Node>,
}

impl SegmentedOption {
    pub fn new(key: u64, value: u64, label: impl Into<String>) -> Self {
        Self {
            key,
            value,
            label: label.into(),
            enabled: true,
            icon: None,
        }
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn icon(mut self, icon: impl Into<Node>) -> Self {
        self.icon = Some(icon.into());
        self
    }
}

/// A controlled single selection. Selecting a segment emits `ItemPress` with its value.
pub struct SegmentedRadioGroup {
    key: u64,
    action: u64,
    label: String,
    options: Vec<SegmentedOption>,
    selected: Option<u64>,
    size: ButtonSize,
    width: GroupWidth,
    enabled: bool,
}

impl SegmentedRadioGroup {
    pub fn new(
        key: u64,
        action: u64,
        label: impl Into<String>,
        options: impl IntoIterator<Item = SegmentedOption>,
    ) -> Self {
        assert_ne!(key, 0, "SegmentedRadioGroup requires a stable nonzero key");
        Self {
            key,
            action,
            label: label.into(),
            options: options.into_iter().collect(),
            selected: None,
            size: ButtonSize::M,
            width: GroupWidth::Auto,
            enabled: true,
        }
    }

    pub fn selected(mut self, value: u64) -> Self {
        self.selected = Some(value);
        self
    }

    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    pub fn width(mut self, width: GroupWidth) -> Self {
        self.width = width;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl From<SegmentedRadioGroup> for Node {
    fn from(group: SegmentedRadioGroup) -> Self {
        let mut options = Vec::with_capacity(group.options.len());
        for option in group.options {
            let selected = group.selected == Some(option.value);
            let mut button = Button::new(option.key, group.action, option.label)
                .size(group.size)
                .variant(ButtonVariant::Ghost)
                .enabled(group.enabled && option.enabled);
            if let Some(icon) = option.icon {
                button = button.leading(icon);
            }
            let mut node = Self::from(button)
                .action_item(option.value)
                .classes(classes!("hover:bg-ripple"));
            node.choice = Some(Choice {
                kind: ChoiceKind::Radio,
                state: selected.into(),
                group: 0,
                tab_stop: false,
            });
            if group.width == GroupWidth::Fill {
                node = node.flex(1.0);
            }
            options.push(node);
        }
        group_choices(group.key, &mut options);
        let mut strip = Self::row()
            .key(group.key)
            .semantic(Semantic::RadioGroup)
            .accessible_name(group.label)
            .align_self(group.width.alignment())
            .padding(3.0)
            .gap(2.0)
            .radius(9.0)
            .background_role(ColorRole::Field)
            .border_role(ColorRole::Border)
            .children(options);
        strip.clip_contents = true;
        strip
    }
}
