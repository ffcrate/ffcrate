use crate::{Node, Rect, Semantic};

/// Insets from the nearest scroll viewport when a sidebar reaches either edge.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StickySpacing {
    pub(crate) top: f32,
    pub(crate) bottom: f32,
}

impl StickySpacing {
    pub fn new(top: f32, bottom: f32) -> Self {
        fn spacing(value: f32) -> f32 {
            if value.is_finite() {
                value.max(0.0)
            } else {
                0.0
            }
        }

        Self {
            top: spacing(top),
            bottom: spacing(bottom),
        }
    }

    /// Return the translation relative to the sidebar's track. Retaining the last
    /// translation lets a tall panel move with the content after a scroll reverses.
    pub fn offset(self, previous: f32, track: Rect, viewport: Rect, panel_height: f32) -> f32 {
        let top = viewport.y + self.top - track.y;
        let bottom = viewport.y + viewport.height - self.bottom - panel_height - track.y;
        let travel = track.height - panel_height;
        if !(previous.is_finite() && top.is_finite() && bottom.is_finite() && travel.is_finite()) {
            return 0.0;
        }

        // A short panel has one stopping point. For a tall panel either edge
        // can stop, so preserve the current translation between those points.
        previous
            .clamp(bottom.min(top), top)
            .clamp(0.0, travel.max(0.0))
    }
}

/// A sidebar that shares scrolling with the surrounding content. Make its outer
/// node a stretched column next to the main content in a row or grid. That slot
/// defines the sidebar's range of motion inside the nearest scroll viewport.
pub struct StickySidebar(Node);

impl StickySidebar {
    pub fn new(key: u64, content: impl Into<Node>) -> Self {
        assert!(key != 0, "StickySidebar requires a nonzero key");
        let mut track = Node::column()
            .key(key)
            .semantic(Semantic::Aside)
            .child(Node::column().child(content));
        track.sticky = Some(StickySpacing::default());
        Self(track)
    }

    pub fn spacing(mut self, top: f32, bottom: f32) -> Self {
        self.0.sticky = Some(StickySpacing::new(top, bottom));
        self
    }
}

impl From<StickySidebar> for Node {
    fn from(sidebar: StickySidebar) -> Self {
        sidebar.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_panel_stops_at_the_top_and_leaves_with_its_track() {
        let spacing = StickySpacing::new(12.0, 8.0);
        let viewport = Rect::new(0.0, 20.0, 200.0, 100.0);
        let offset =
            |track_top| spacing.offset(0.0, Rect::new(0.0, track_top, 80.0, 300.0), viewport, 60.0);
        assert_eq!(offset(45.0), 0.0);
        assert_eq!(offset(-50.0), 82.0);
        assert_eq!(offset(-250.0), 240.0);
    }
}
