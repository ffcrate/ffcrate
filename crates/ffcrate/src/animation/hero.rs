use crate::{Easing, GlobalId, Node};

/// Animate a shared view between its source and destination in one window.
/// Render one endpoint for this ID per frame. A spacer can reserve its old space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hero {
    id: GlobalId,
    duration: u32,
    easing: Easing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HeroSpec {
    pub(crate) id: u64,
    pub(crate) duration: u32,
    pub(crate) easing: Easing,
    pub(crate) destination: bool,
}

impl Hero {
    pub const fn new(id: GlobalId) -> Self {
        Self {
            id,
            duration: 320,
            easing: Easing::EaseInOut,
        }
    }

    pub const fn duration(mut self, milliseconds: u32) -> Self {
        self.duration = milliseconds;
        self
    }

    pub const fn easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }

    pub fn source(self, view: impl Into<Node>) -> Node {
        self.attach(view.into(), false)
    }

    pub fn destination(self, view: impl Into<Node>) -> Node {
        self.attach(view.into(), true)
    }

    fn attach(self, view: Node, destination: bool) -> Node {
        let mut view = view.global_id(self.id);
        view.hero = Some(HeroSpec {
            id: self.id.key(),
            duration: self.duration,
            easing: self.easing,
            destination,
        });
        view
    }
}
