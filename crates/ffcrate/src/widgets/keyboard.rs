use crate::{Basis, Distribution, Edges, Node};

/// How a chat that is showing older messages follows changes to its viewport.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum KeyboardLiftBehavior {
    /// Keep the same messages at the top while reading history.
    #[default]
    WhenAtEnd,
    /// Keep the same messages at the bottom while the keyboard moves.
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum KeyboardLayout {
    Sticky(f32),
    Dock(f32),
    Chat(KeyboardLiftBehavior),
}

/// Moves a footer above the docked software keyboard while keeping its layout slot.
pub struct KeyboardStickyView {
    content: Node,
    gap: f32,
}

impl KeyboardStickyView {
    pub fn new(content: impl Into<Node>) -> Self {
        Self {
            content: Node::column()
                .named_component("KeyboardStickyView")
                .child(content),
            gap: 0.0,
        }
    }

    /// Leave extra space between the footer and an overlapping keyboard.
    pub fn keyboard_gap(mut self, points: f32) -> Self {
        if points.is_finite() {
            self.gap = points.max(0.0);
        }
        self
    }
}

impl From<KeyboardStickyView> for Node {
    fn from(mut footer: KeyboardStickyView) -> Self {
        footer.content.keyboard = Some(KeyboardLayout::Sticky(footer.gap));
        footer.content
    }
}

/// A vertical message list in chronological order. It opens at the newest
/// message and follows the end while the reader is near it.
pub struct KeyboardChatScrollView(Node);

impl KeyboardChatScrollView {
    pub fn new(key: u64, messages: impl IntoIterator<Item = Node>) -> Self {
        assert!(key != 0, "KeyboardChatScrollView requires a nonzero key");
        let list = Node::scroll_view()
            .key(key)
            .named_component("KeyboardChatScrollView")
            .justify_content(Distribution::End)
            .children(messages);
        Self(list).lift_behavior(KeyboardLiftBehavior::default())
    }

    pub fn lift_behavior(mut self, behavior: KeyboardLiftBehavior) -> Self {
        self.0.keyboard = Some(KeyboardLayout::Chat(behavior));
        self
    }

    pub fn gap(mut self, points: f32) -> Self {
        self.0 = self.0.gap(points);
        self
    }

    pub fn content_padding(mut self, padding: Edges) -> Self {
        self.0 = self.0.content_padding(padding);
        self
    }

    /// Fit the list and footer into one bounded slot. Give the resulting node a
    /// height or flex it inside a bounded parent. The footer's measured height
    /// sets the space available for the list, including when an editor grows.
    pub fn with_composer(self, composer: KeyboardStickyView) -> Node {
        let mut dock = Node::column()
            .gap(8.0)
            .child(self.0.flex(1.0).flex_basis(Basis::Pixels(0.0)))
            .child(composer.content);
        dock.keyboard = Some(KeyboardLayout::Dock(composer.gap));
        dock
    }
}

impl From<KeyboardChatScrollView> for Node {
    fn from(list: KeyboardChatScrollView) -> Self {
        list.0
    }
}
