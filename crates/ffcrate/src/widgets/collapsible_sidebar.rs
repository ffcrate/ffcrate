use crate::{Animate, Node, Semantic, Transition};

/// A position in a horizontal layout whose width changes while the sidebar
/// keeps its full layout and state. Give each sidebar a stable key.
pub struct CollapsibleSidebar {
    key: u64,
    width: f32,
    open: bool,
    duration: u32,
    content: Node,
}

impl CollapsibleSidebar {
    pub const DEFAULT_DURATION: u32 = 200;

    pub fn new(key: u64, width: f32, content: impl Into<Node>) -> Self {
        assert!(key != 0, "CollapsibleSidebar requires a nonzero key");
        Self {
            key,
            width: if width.is_finite() {
                width.max(0.0)
            } else {
                0.0
            },
            open: true,
            duration: Self::DEFAULT_DURATION,
            content: content.into(),
        }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn duration_ms(mut self, duration: u32) -> Self {
        self.duration = duration;
        self
    }

    pub fn width_transition(duration: u32) -> Transition {
        Transition::new(Animate::Width, duration)
    }
}

impl From<CollapsibleSidebar> for Node {
    fn from(sidebar: CollapsibleSidebar) -> Self {
        let open = sidebar.open && sidebar.width > 0.0;
        let mut viewport = Node::row()
            .key(sidebar.key)
            .semantic(Semantic::Aside)
            .width(if open { sidebar.width } else { 0.0 })
            .flex_shrink(0.0)
            .transition(CollapsibleSidebar::width_transition(sidebar.duration))
            .child(sidebar.content.width(sidebar.width).flex(0.0).inert(!open));
        viewport.clip_contents = true;
        viewport
    }
}
