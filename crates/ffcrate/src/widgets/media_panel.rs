use crate::{
    Animate, ColorRole, DeviceOrientation, Edges, Extent, GlobalId, Insets, Node, Orientation,
    Rect, Size, Transition, ViewportSnapshot,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MediaKind {
    #[default]
    Floating,
    Bottom,
    Conference,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MediaPosition {
    #[default]
    Hidden,
    Mini,
    Mid,
    Fullscreen,
}

/// Geometry for both the player and the rest of the app, in local coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MediaLayout {
    pub window: Rect,
    pub application: Rect,
    pub panel: Option<Rect>,
    /// Aspect-fit media surface, in the same coordinates as the panel.
    pub video: Option<Rect>,
    pub controls: Rect,
    pub position: MediaPosition,
    pub covers_application: bool,
}

/// Composes a player with an app without coupling the layout to a video backend.
pub struct MediaPanel {
    id: GlobalId,
    kind: MediaKind,
    position: MediaPosition,
    auto_fullscreen: bool,
    aspect_ratio: f32,
    transition_ms: u32,
    drag_y: Option<f32>,
}

impl MediaPanel {
    pub fn new(id: GlobalId, kind: MediaKind, position: MediaPosition) -> Self {
        Self {
            id,
            kind,
            position,
            auto_fullscreen: false,
            aspect_ratio: 16.0 / 9.0,
            transition_ms: 260,
            drag_y: None,
        }
    }

    pub fn aspect_ratio(mut self, ratio: f32) -> Self {
        if ratio.is_finite() && ratio > 0.0 {
            self.aspect_ratio = ratio;
        }
        self
    }

    /// Follow committed display rotations for a floating player in Mid on a device with a pose reading.
    pub fn fullscreen_on_rotation(mut self, enabled: bool) -> Self {
        self.auto_fullscreen = enabled;
        self
    }

    /// Set the duration of a position change in milliseconds. Zero applies it immediately.
    pub fn transition_ms(mut self, milliseconds: u32) -> Self {
        self.transition_ms = milliseconds;
        self
    }

    /// Follow a pan's total vertical translation. Clear it on release or cancellation.
    pub fn drag_offset(mut self, translation_y: Option<f32>) -> Self {
        self.drag_y = translation_y.filter(|value| value.is_finite());
        self
    }

    pub fn layout_viewport(&self, viewport: ViewportSnapshot) -> MediaLayout {
        let dimensions = viewport.dimensions;
        self.layout(
            dimensions.root().into(),
            viewport.safe_area().insets().into(),
            viewport.orientation,
        )
    }

    pub fn layout(&self, size: Size, safe_area: Edges, orientation: Orientation) -> MediaLayout {
        let size = Extent::new(size.width, size.height);
        let window = Rect::new(0.0, 0.0, size.width(), size.height());
        let edges = Insets::new(
            safe_area.top,
            safe_area.right,
            safe_area.bottom,
            safe_area.left,
        );
        let mut safe = window.inset(edges.into());
        safe.x = safe.x.min(window.width);
        safe.y = safe.y.min(window.height);
        let position = self.resolve(self.position, orientation);
        let layout = self.geometry(window, safe, position);
        if let Some(offset) = self.drag_y.filter(|offset| *offset != 0.0) {
            let target = self.resolve(self.adjacent(position, offset < 0.0), orientation);
            if target != position {
                return self.interpolate(layout, self.geometry(window, safe, target), offset);
            }
        }
        layout
    }

    fn resolve(&self, position: MediaPosition, orientation: Orientation) -> MediaPosition {
        match (self.kind, position) {
            (MediaKind::Floating, MediaPosition::Mid)
                if self.auto_fullscreen
                    && orientation.device != DeviceOrientation::Unknown
                    && orientation.screen.landscape() == Some(true) =>
            {
                MediaPosition::Fullscreen
            }
            (MediaKind::Bottom | MediaKind::Conference, MediaPosition::Fullscreen) => {
                MediaPosition::Mid
            }
            (_, position) => position,
        }
    }

    fn geometry(&self, window: Rect, safe: Rect, position: MediaPosition) -> MediaLayout {
        let (panel, application, covers_application) = match (self.kind, position) {
            (_, MediaPosition::Hidden) => (None, safe, false),
            (_, MediaPosition::Fullscreen) => (Some(window), safe, true),
            (MediaKind::Conference, MediaPosition::Mid) => (Some(window), safe, true),
            (MediaKind::Floating, MediaPosition::Mid) => {
                let height = (safe.width / self.aspect_ratio).min(safe.height * 0.62);
                let panel = Rect::new(safe.x, safe.y, safe.width, height);
                let remaining =
                    Rect::new(safe.x, safe.y + height, safe.width, safe.height - height);
                (Some(panel), remaining, false)
            }
            (kind, position) => {
                let preferred = match (kind, position) {
                    (MediaKind::Bottom, MediaPosition::Mid) => (safe.height * 0.6).min(232.0),
                    (MediaKind::Bottom, _) => 68.0,
                    _ => 60.0,
                };
                let height = preferred.min(safe.height);
                let panel = Rect::new(safe.x, safe.y + safe.height - height, safe.width, height);
                (
                    Some(panel),
                    Rect::new(safe.x, safe.y, safe.width, safe.height - height),
                    false,
                )
            }
        };
        let controls = panel.map_or(safe, |frame| frame.intersection(safe));
        let video = panel.map(|frame| {
            let bounds = if position == MediaPosition::Fullscreen && window.width > window.height {
                Rect::new(controls.x, frame.y, controls.width, frame.height)
            } else {
                controls
            };
            let width = bounds.width.min(bounds.height * self.aspect_ratio);
            let height = width / self.aspect_ratio;
            let x = if position == MediaPosition::Mini {
                bounds.x
            } else {
                bounds.x + (bounds.width - width) / 2.0
            };
            Rect::new(x, bounds.y + (bounds.height - height) / 2.0, width, height)
        });
        MediaLayout {
            window,
            application,
            panel,
            video,
            controls,
            position,
            covers_application,
        }
    }

    /// Choose the next committed position when a vertical drag finishes.
    pub fn after_drag(&self, layout: MediaLayout, distance_y: f32, speed_y: f32) -> MediaPosition {
        let distance_y = if distance_y.is_finite() {
            distance_y
        } else {
            0.0
        };
        let speed_y = if speed_y.is_finite() { speed_y } else { 0.0 };
        let projected = distance_y + speed_y * 0.12;
        if projected.abs() > 32.0 {
            return self.adjacent(layout.position, projected < 0.0);
        }
        self.position
    }

    fn adjacent(&self, position: MediaPosition, up: bool) -> MediaPosition {
        match (position, up) {
            (MediaPosition::Hidden, true) => MediaPosition::Mini,
            (MediaPosition::Mini, true) => MediaPosition::Mid,
            (MediaPosition::Mini, false) => MediaPosition::Hidden,
            (MediaPosition::Fullscreen | MediaPosition::Mid, false) => MediaPosition::Mini,
            _ => self.position,
        }
    }

    fn interpolate(&self, mut from: MediaLayout, mut to: MediaLayout, offset: f32) -> MediaLayout {
        if from.panel.is_none() {
            from = self.parked(from);
        }
        if to.panel.is_none() {
            to = self.parked(to);
        }
        let (origin, target) = (from.panel.unwrap(), to.panel.unwrap());
        let travel = (origin.y - target.y)
            .abs()
            .max((origin.y + origin.height - target.y - target.height).abs());
        let amount = (offset.abs() / travel.max(48.0)).min(1.0);
        MediaLayout {
            application: blend(from.application, to.application, amount),
            panel: Some(blend(origin, target, amount)),
            video: from
                .video
                .zip(to.video)
                .map(|(from, to)| blend(from, to, amount)),
            controls: blend(from.controls, to.controls, amount),
            ..from
        }
    }

    fn parked(&self, hidden: MediaLayout) -> MediaLayout {
        let mini = self.geometry(hidden.window, hidden.application, MediaPosition::Mini);
        let downward = hidden.window.height - mini.panel.unwrap().y;
        let translate = |rectangle: Rect| {
            Rect::new(
                rectangle.x,
                rectangle.y + downward,
                rectangle.width,
                rectangle.height,
            )
        };
        MediaLayout {
            panel: mini.panel.map(translate),
            video: mini.video.map(translate),
            controls: translate(mini.controls),
            ..hidden
        }
    }

    /// Lay out a complete player in the panel's safe controls area.
    /// The player's root and child keys stay stable while its available bounds change.
    /// Animated panels retain the player while it is hidden. A duration of zero unmounts it.
    pub fn render(
        &self,
        layout: MediaLayout,
        application: impl Into<Node>,
        player: impl Into<Node>,
    ) -> Node {
        self.compose(layout, application.into(), None, player.into())
    }

    /// Fill the video frame with a caller-supplied surface and draw safe-area controls above it.
    pub fn render_with_controls(
        &self,
        layout: MediaLayout,
        application: impl Into<Node>,
        video: impl Into<Node>,
        controls: impl Into<Node>,
    ) -> Node {
        self.compose(
            layout,
            application.into(),
            Some(video.into()),
            controls.into(),
        )
    }

    fn compose(
        &self,
        layout: MediaLayout,
        application: Node,
        video: Option<Node>,
        controls: Node,
    ) -> Node {
        // Follow the pointer immediately and keep the transition tracks so
        // releasing settles from the exact geometry last drawn.
        let motion = (self.transition_ms != 0).then_some(if self.drag_y.is_some() {
            0
        } else {
            self.transition_ms
        });
        let mut application =
            position(Node::stack().child(application), layout.application, motion)
                .inert(layout.covers_application)
                .opacity(if layout.covers_application && self.drag_y.is_none() {
                    0.0
                } else {
                    1.0
                });
        if let Some(milliseconds) = motion {
            application = application.transition(Transition::new(Animate::Opacity, milliseconds));
        }
        let mut view = Node::stack()
            .width(layout.window.width)
            .height(layout.window.height)
            .child(application);
        view.clip_contents = true;
        let hidden = layout.panel.is_none();
        if hidden && self.transition_ms == 0 {
            return view;
        }
        let layout = if hidden { self.parked(layout) } else { layout };
        let panel = layout.panel.unwrap();
        let slot = |child, bounds: Rect| {
            let local = Rect::new(
                bounds.x - panel.x,
                bounds.y - panel.y,
                bounds.width,
                bounds.height,
            );
            position(Node::stack().child(child), local, motion)
        };
        let mut frame = Node::stack()
            .global_id(self.id)
            .background_role(ColorRole::Background)
            .inert(hidden)
            .opacity(if hidden { 0.0 } else { 1.0 });
        frame.clip_contents = true;
        if let Some(video) = video {
            frame = frame.child(slot(video, layout.video.unwrap_or_default()));
        }
        frame = frame.child(slot(controls, layout.controls));
        if let Some(milliseconds) = motion {
            frame = frame.transition(Transition::new(Animate::Opacity, milliseconds));
        }
        view.child(position(frame, panel, motion))
    }
}

fn blend(from: Rect, to: Rect, amount: f32) -> Rect {
    let between = |a: f32, b| a + (b - a) * amount;
    Rect::new(
        between(from.x, to.x),
        between(from.y, to.y),
        between(from.width, to.width),
        between(from.height, to.height),
    )
}

fn position(node: Node, frame: Rect, motion: Option<u32>) -> Node {
    let mut node = node
        .width(frame.width)
        .height(frame.height)
        .translate(frame.x, frame.y);
    if let Some(milliseconds) = motion {
        for property in [
            Animate::Width,
            Animate::Height,
            Animate::TranslateX,
            Animate::TranslateY,
        ] {
            node = node.transition(Transition::new(property, milliseconds));
        }
    }
    node
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ScreenOrientation;

    #[test]
    fn mid_reserves_real_viewport_space_and_fullscreen_waits_for_actual_rotation() {
        let media = MediaPanel::new(GlobalId::new(33), MediaKind::Floating, MediaPosition::Mid)
            .fullscreen_on_rotation(true);
        let insets = Edges {
            top: 24.0,
            right: 10.0,
            bottom: 16.0,
            left: 10.0,
        };
        let mut orientation = Orientation {
            device: DeviceOrientation::LandscapeLeft,
            screen: ScreenOrientation::Portrait,
            rotation: None,
        };
        let mid = media.layout(Size::new(400.0, 800.0), insets, orientation);
        assert_eq!(mid.position, MediaPosition::Mid);
        let player = mid.panel.unwrap();
        assert_eq!(mid.application.y, player.y + player.height);
        assert_eq!(mid.application.y + mid.application.height, 784.0);
        orientation.screen = ScreenOrientation::Landscape;
        let rotated = media.layout(Size::new(800.0, 400.0), insets, orientation);
        assert!(rotated.covers_application);
        assert_eq!(rotated.panel, Some(Rect::new(0.0, 0.0, 800.0, 400.0)));
        assert_eq!(rotated.controls, Rect::new(10.0, 24.0, 780.0, 360.0));
        assert_eq!(media.after_drag(rotated, 45.0, 0.0), MediaPosition::Mini);
        orientation.device = DeviceOrientation::PortraitUp;
        assert_eq!(
            media.layout(Size::new(800.0, 400.0), insets, orientation),
            rotated
        );
        orientation.screen = ScreenOrientation::Portrait;
        assert_eq!(
            media.layout(Size::new(400.0, 800.0), insets, orientation),
            mid
        );
    }

    #[test]
    fn mini_and_bottom_reserve_bottom_space_and_conference_expands_to_the_window() {
        let size = Size::new(420.0, 780.0);
        let window = Rect::new(0.0, 0.0, size.width, size.height);
        for kind in [
            MediaKind::Floating,
            MediaKind::Bottom,
            MediaKind::Conference,
        ] {
            let mini = MediaPanel::new(GlobalId::new(1), kind, MediaPosition::Mini).layout(
                size,
                Edges::default(),
                Orientation::default(),
            );
            assert_eq!(mini.application.height, mini.panel.unwrap().y);
        }
        let conference = MediaPanel::new(
            GlobalId::new(1),
            MediaKind::Conference,
            MediaPosition::Mid,
        )
        .layout(size, Edges::default(), Orientation::default());
        assert_eq!(conference.panel, Some(window));
        assert!(conference.covers_application);
    }

    #[test]
    fn drag_tracks_panel_video_and_app_bounds_before_committing() {
        let size = Size::new(390.0, 760.0);
        let layout = |kind, position, offset| {
            MediaPanel::new(GlobalId::new(1), kind, position)
                .drag_offset(offset)
                .layout(size, Edges::all(10.0), Orientation::default())
        };
        for kind in [
            MediaKind::Floating,
            MediaKind::Bottom,
            MediaKind::Conference,
        ] {
            let start = layout(kind, MediaPosition::Mini, None);
            let end = layout(kind, MediaPosition::Mid, None);
            let moving = layout(kind, MediaPosition::Mini, Some(-85.0));
            assert_eq!(moving.position, MediaPosition::Mini);
            assert!(
                end.panel.unwrap().y < moving.panel.unwrap().y
                    && moving.panel.unwrap().y < start.panel.unwrap().y
            );
            assert!(moving.video.unwrap().width > start.video.unwrap().width);
            assert_ne!(moving.application, start.application);
        }
        let start = layout(MediaKind::Floating, MediaPosition::Mini, None);
        let closing = layout(MediaKind::Floating, MediaPosition::Mini, Some(30.0));
        assert!(closing.panel.unwrap().y > start.panel.unwrap().y);
        assert!(closing.application.height > start.application.height);
    }
}
