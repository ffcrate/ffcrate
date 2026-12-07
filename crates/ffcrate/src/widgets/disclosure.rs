use alloc::{string::String, vec::Vec};

use crate::{
    Align, Animate, BuiltinIcon, ColorRole, IconSize, Node, Semantic, Transition, classes,
};

/// A controlled spoiler that animates the available height and keeps its content mounted.
pub struct Disclosure {
    key: u64,
    panel: u64,
    action: u64,
    label: String,
    content: Node,
    open: bool,
    enabled: bool,
    duration: u32,
}

impl Disclosure {
    pub fn new(
        key: u64,
        panel: u64,
        action: u64,
        label: impl Into<String>,
        content: impl Into<Node>,
    ) -> Self {
        assert!(
            key != 0 && panel != 0 && panel != key,
            "disclosure keys must be nonzero and distinct"
        );
        Self {
            key,
            panel,
            action,
            label: label.into(),
            content: content.into(),
            open: false,
            enabled: true,
            duration: 220,
        }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn duration_ms(mut self, duration: u32) -> Self {
        self.duration = duration;
        self
    }
}

impl From<Disclosure> for Node {
    fn from(disclosure: Disclosure) -> Self {
        let trigger = Self::pressable()
            .key(disclosure.key)
            .action(disclosure.action)
            .enabled(disclosure.enabled)
            .semantic(Semantic::DisclosureTrigger {
                panel: disclosure.panel,
                open: disclosure.open,
            })
            .align(Align::Center)
            .gap(8.0)
            .padding_xy(12.0, 10.0)
            .classes(classes!("hover:bg-control ripple"))
            .children([
                Self::label()
                    .text(disclosure.label)
                    .bold(true)
                    .font_size(14.0)
                    .color_role(ColorRole::Text)
                    .wrap(true)
                    .flex_grow(1.0)
                    .flex_shrink(1.0),
                BuiltinIcon::ChevronRight
                    .render(IconSize::S)
                    .color_role(ColorRole::Secondary)
                    .semantic(Semantic::DisclosureIndicator {
                        panel: disclosure.panel,
                        milliseconds: disclosure.duration,
                    }),
            ]);
        let mut content = Self::column()
            .key(disclosure.panel)
            .semantic(Semantic::DisclosurePanel {
                trigger: disclosure.key,
            })
            .inert(!disclosure.open)
            .transition(Transition::new(Animate::Collapse, disclosure.duration))
            // The outer grid item can reach a height of zero. Padding belongs to its content.
            .child(
                Self::column().child(
                    Self::column()
                        .padding_xy(12.0, 10.0)
                        .child(disclosure.content),
                ),
            );
        content.style.collapse = Some(if disclosure.open { 1.0 } else { 0.0 });
        content.clip_contents = true;
        let mut frame = Self::column()
            .semantic(Semantic::DisclosureFrame {
                trigger: disclosure.key,
            })
            .padding(1.0)
            .background_role(ColorRole::Surface)
            .border_role(ColorRole::Border)
            .radius(9.0)
            .child(Self::column().semantic(Semantic::Heading(3)).child(trigger))
            .child(content);
        frame.clip_contents = true;
        frame
    }
}

/// Composes controlled disclosures. The scene can keep one or several items open.
pub type AccordionItem = Disclosure;

pub struct Accordion {
    label: String,
    items: Vec<AccordionItem>,
}

impl Accordion {
    pub fn new(label: impl Into<String>, items: impl IntoIterator<Item = AccordionItem>) -> Self {
        Self {
            label: label.into(),
            items: items.into_iter().collect(),
        }
    }
}

impl From<Accordion> for Node {
    fn from(group: Accordion) -> Self {
        Self::column()
            .semantic(Semantic::Group)
            .accessible_name(group.label)
            .gap(6.0)
            .children(group.items.into_iter().map(Node::from))
    }
}
