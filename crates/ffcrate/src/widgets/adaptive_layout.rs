use crate::{Node, Size};

/// A screen with a cover behind a scrolling sheet and a fixed header.
/// Keep `key` stable across resizes to preserve the current scroll position.
pub struct AdaptiveLayout {
    key: u64,
    background: Node,
    header: Node,
    content: Node,
    spec: RevealSpec,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RevealSpec {
    pub(crate) header: f32,
    pub(crate) cover: Option<f32>,
    pub(crate) radius: f32,
    pub(crate) snap: bool,
}

impl AdaptiveLayout {
    pub fn new(
        key: u64,
        background: impl Into<Node>,
        header: impl Into<Node>,
        content: impl Into<Node>,
    ) -> Self {
        assert!(key != 0, "the reveal scroller requires a stable key");
        Self {
            key,
            background: background.into(),
            header: header.into(),
            content: content.into(),
            spec: RevealSpec {
                header: 48.0,
                cover: None,
                radius: 20.0,
                snap: true,
            },
        }
    }

    pub fn header_height(mut self, height: f32) -> Self {
        self.spec.header = distance(height);
        self
    }

    pub fn cover_height(mut self, height: f32) -> Self {
        self.spec.cover = Some(distance(height));
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.spec.radius = distance(radius);
        self
    }

    /// Settle at the cover or the header when scrolling ends between them.
    pub fn snap(mut self, enabled: bool) -> Self {
        self.spec.snap = enabled;
        self
    }

    /// Compute the travel from the same local viewport used by both renderers.
    pub fn reveal_travel(size: Size, header: f32, cover: Option<f32>) -> f32 {
        RevealSpec {
            header,
            cover,
            radius: 0.0,
            snap: true,
        }
        .geometry(size)
        .travel
    }

    /// Keep the same fraction of the cover, or the same content depth after it.
    pub fn rebase_scroll(offset: f32, previous_travel: f32, travel: f32) -> f32 {
        let offset = distance(offset);
        let previous = distance(previous_travel);
        let next = distance(travel);
        if previous == 0.0 {
            if offset > 0.0 {
                return next + offset;
            }
            return 0.0;
        }
        if offset >= previous {
            next + (offset - previous)
        } else {
            next * (offset / previous)
        }
    }
}

impl From<AdaptiveLayout> for Node {
    fn from(layout: AdaptiveLayout) -> Self {
        let mut scroll = Node::scroll_view()
            .key(layout.key)
            .child(Node::stack().child(layout.header))
            .child(Node::view().child(layout.content));
        scroll.reveal = Some(layout.spec);
        Node::stack()
            .child(Node::stack().child(layout.background))
            .child(scroll)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RevealGeometry {
    pub(crate) header: f32,
    pub(crate) travel: f32,
    pub(crate) viewport: f32,
}

impl RevealGeometry {
    pub(crate) fn progress(self, offset: f32) -> f32 {
        if self.travel > 0.0 {
            (offset / self.travel).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }
}

impl RevealSpec {
    pub(crate) fn geometry(self, size: Size) -> RevealGeometry {
        let height = distance(size.height);
        let header = distance(self.header).min(height);
        let default_cover = (distance(size.width) / 1.85)
            .min(height * if size.width < 600.0 { 0.62 } else { 0.44 });
        let maximum = (height - (height - header).min(48.0)).max(header);
        let cover = self
            .cover
            .map_or(default_cover, distance)
            .clamp(header, maximum);
        RevealGeometry {
            header,
            travel: cover - header,
            viewport: height - header,
        }
    }
}

fn distance(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resizing_preserves_partial_progress_and_scrolled_content_depth() {
        assert_eq!(AdaptiveLayout::rebase_scroll(0.0, 120.0, 80.0), 0.0);
        assert_eq!(AdaptiveLayout::rebase_scroll(30.0, 120.0, 80.0), 20.0);
        assert_eq!(AdaptiveLayout::rebase_scroll(120.0, 120.0, 80.0), 80.0);
        assert_eq!(AdaptiveLayout::rebase_scroll(150.0, 120.0, 80.0), 110.0);
        assert_eq!(AdaptiveLayout::rebase_scroll(30.0, 0.0, 80.0), 110.0);
    }
}
