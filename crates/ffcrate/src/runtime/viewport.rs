use alloc::vec::Vec;

use crate::{
    Dimensions, Extent, Model, Orientation, Rotation, SafeArea, ScreenOrientation, Size,
    runtime::safe_area::MeasurementRead::Viewport,
};

/// Measurements and orientations taken at a single host layout commit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportSample {
    pub dimensions: Dimensions,
    pub orientation: Orientation,
    rotating_window: bool,
}

impl ViewportSample {
    pub const fn new(dimensions: Dimensions, orientation: Orientation) -> Self {
        Self {
            dimensions,
            orientation,
            rotating_window: false,
        }
    }

    /// Use for an orientation-constrained root which rotates with the display.
    /// Ordinary desktop, split-screen and resizable windows use their own shape.
    pub const fn rotates_with_display(mut self, enabled: bool) -> Self {
        self.rotating_window = enabled;
        self
    }

    fn is_coherent(self) -> bool {
        let Some(landscape) = self.orientation.screen.landscape() else {
            return true;
        };
        let matches = |extent: Extent| extent.landscape().is_none_or(|axis| axis == landscape);
        self.dimensions.screen().is_none_or(matches)
            && (!self.rotating_window || matches(self.dimensions.window()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportSnapshot {
    pub revision: u64,
    pub dimensions: Dimensions,
    pub orientation: Orientation,
}

impl ViewportSnapshot {
    /// Safe area committed together with the dimensions and orientation.
    pub const fn safe_area(self) -> SafeArea {
        self.dimensions.safe_area_metrics()
    }
}

#[derive(Clone)]
pub(crate) struct ViewportHistory {
    pub(crate) current: ViewportSnapshot,
    pub(crate) measured: Vec<ViewportSnapshot>,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ViewportRead {
    Snapshot(u64, Option<ViewportSnapshot>),
    Dimensions(u64, Option<Dimensions>),
    Orientation(u64, Option<Orientation>),
    History(
        u64,
        ScreenOrientation,
        Option<Rotation>,
        Option<ViewportSnapshot>,
    ),
}

impl ViewportRead {
    pub(crate) fn matches(self, model: &Model) -> bool {
        match self {
            Self::Snapshot(window, value) => model.measured_viewport(window) == value,
            Self::Dimensions(window, value) => {
                model.measured_viewport(window).map(|v| v.dimensions) == value
            }
            Self::Orientation(window, value) => {
                model.measured_viewport(window).map(|v| v.orientation) == value
            }
            Self::History(window, screen, rotation, value) => {
                model.measured_for(window, screen, rotation) == value
            }
        }
    }
}

impl Model {
    pub fn viewport(&self, window: u64) -> Option<ViewportSnapshot> {
        let value = self.measured_viewport(window);
        self.1
            .observe_measurement(Viewport(ViewportRead::Snapshot(window, value)));
        value
    }

    pub fn dimensions(&self, window: u64) -> Option<Dimensions> {
        let value = self
            .measured_viewport(window)
            .map(|snapshot| snapshot.dimensions);
        self.1
            .observe_measurement(Viewport(ViewportRead::Dimensions(window, value)));
        value
    }

    pub fn orientation(&self, window: u64) -> Option<Orientation> {
        let value = self
            .measured_viewport(window)
            .map(|snapshot| snapshot.orientation);
        self.1
            .observe_measurement(Viewport(ViewportRead::Orientation(window, value)));
        value
    }

    /// The last measured snapshot for a previous display orientation. Useful
    /// as a prediction while a host waits for the new actual layout.
    pub fn viewport_for(
        &self,
        window: u64,
        screen: ScreenOrientation,
        rotation: Option<Rotation>,
    ) -> Option<ViewportSnapshot> {
        let value = self.measured_for(window, screen, rotation);
        self.1.observe_measurement(Viewport(ViewportRead::History(
            window, screen, rotation, value,
        )));
        value
    }

    pub(crate) fn measured_viewport(&self, window: u64) -> Option<ViewportSnapshot> {
        self.3
            .viewports
            .get(&window)
            .map(|viewport| viewport.current)
    }

    fn measured_for(
        &self,
        window: u64,
        screen: ScreenOrientation,
        rotation: Option<Rotation>,
    ) -> Option<ViewportSnapshot> {
        self.3
            .viewports
            .get(&window)?
            .measured
            .iter()
            .copied()
            .find(|sample| {
                sample.orientation.screen == screen && sample.orientation.rotation == rotation
            })
    }

    /// Publish only complete, changed host samples. `false` keeps the previous
    /// revision, including during an orientation update with stale screen bounds.
    pub fn publish_viewport(&mut self, window: u64, sample: ViewportSample) -> bool {
        if !sample.is_coherent()
            || self.measured_viewport(window).is_some_and(|old| {
                old.dimensions == sample.dimensions && old.orientation == sample.orientation
            })
        {
            return false;
        }
        let snapshot = ViewportSnapshot {
            revision: self
                .measured_viewport(window)
                .map_or(1, |old| old.revision.saturating_add(1)),
            dimensions: sample.dimensions,
            orientation: sample.orientation,
        };
        self.3.standalone.remove(&window);
        let history = self
            .3
            .viewports
            .entry(window)
            .or_insert_with(|| ViewportHistory {
                current: snapshot,
                measured: Vec::new(),
            });
        history.current = snapshot;
        history.measured.retain(|old| {
            old.orientation.screen != snapshot.orientation.screen
                || old.orientation.rotation != snapshot.orientation.rotation
        });
        history.measured.push(snapshot);
        true
    }
}

impl From<Extent> for Size {
    fn from(extent: Extent) -> Self {
        Self::new(extent.width(), extent.height())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DeviceOrientation, Insets};

    #[test]
    fn safe_area_and_viewport_share_one_revision_after_the_first_sample() {
        let mut model = Model::default();
        let area = SafeArea::from_window(Insets::new(57.0, 0.0, 34.0, 0.0));
        assert!(model.publish_safe_area(7, area));
        assert_eq!(model.safe_area(7), Some(area));
        assert!(model.viewport(7).is_none());

        let root = area.consume(Insets::new(57.0, 0.0, 0.0, 0.0));
        let dimensions = Dimensions::new(Extent::new(402.0, 874.0), 3.0)
            .with_root(Extent::new(402.0, 817.0))
            .with_safe_area_metrics(root);
        let orientation = Orientation::default();
        assert!(model.publish_viewport(7, ViewportSample::new(dimensions, orientation)));
        assert!(!model.3.standalone.contains_key(&7));
        let snapshot = model.viewport(7).unwrap();
        assert_eq!(model.safe_area(7), Some(snapshot.safe_area()));
        assert_eq!(snapshot.safe_area(), root);

        let next = root.consume(Insets::new(0.0, 0.0, 34.0, 0.0));
        assert!(model.publish_safe_area(7, next));
        assert!(!model.publish_safe_area(7, next));
        let updated = model.viewport(7).unwrap();
        assert_eq!(updated.revision, snapshot.revision + 1);
        assert_eq!(updated.orientation, orientation);
        assert_eq!(updated.dimensions.window(), dimensions.window());
        assert_eq!(model.safe_area(7), Some(updated.safe_area()));
        assert_eq!(updated.safe_area().system_insets(), area.system_insets());
    }

    #[test]
    fn rotation_and_size_share_one_revision_even_with_out_of_order_measurements() {
        let mut model = Model::default();
        let publish = |model: &mut Model, w, h, screen, device| {
            model.publish_viewport(
                7,
                ViewportSample::new(
                    Dimensions::new(Extent::new(w, h), 2.0),
                    Orientation {
                        device,
                        screen,
                        rotation: None,
                    },
                )
                .rotates_with_display(true),
            )
        };
        assert!(publish(
            &mut model,
            390.0,
            844.0,
            ScreenOrientation::Portrait,
            DeviceOrientation::PortraitUp
        ));
        assert!(publish(
            &mut model,
            390.0,
            844.0,
            ScreenOrientation::Portrait,
            DeviceOrientation::LandscapeLeft
        ));
        assert!(!publish(
            &mut model,
            390.0,
            844.0,
            ScreenOrientation::Landscape,
            DeviceOrientation::LandscapeLeft
        ));
        assert!(!publish(
            &mut model,
            844.0,
            390.0,
            ScreenOrientation::Portrait,
            DeviceOrientation::LandscapeLeft
        ));
        assert!(publish(
            &mut model,
            844.0,
            390.0,
            ScreenOrientation::Landscape,
            DeviceOrientation::LandscapeLeft
        ));
        let committed = model.viewport(7).unwrap();
        assert_eq!(committed.revision, 3);
        assert_eq!(committed.dimensions.window().width(), 844.0);
        assert_eq!(committed.orientation.screen, ScreenOrientation::Landscape);
        assert_eq!(
            model
                .viewport_for(7, ScreenOrientation::Portrait, None)
                .unwrap()
                .revision,
            2
        );
    }

    #[test]
    fn a_resizable_window_can_be_portrait_on_a_landscape_display() {
        let mut model = Model::default();
        let dims = Dimensions::new(Extent::new(400.0, 800.0), 2.0)
            .with_screen(Extent::new(1920.0, 1080.0));
        let sample = ViewportSample::new(
            dims,
            Orientation {
                screen: ScreenOrientation::Landscape,
                ..Default::default()
            },
        );
        assert!(model.publish_viewport(1, sample));
        assert!(!model.publish_viewport(1, sample));
        assert!(model.viewport(2).is_none());
    }

    #[test]
    fn device_pose_keeps_a_retained_dimensions_only_scope() {
        use crate::{GlobalId, Node, View, hooks::Scope};
        use core::cell::Cell;

        let mut model = Model::default();
        let view = View {
            window: 7,
            route: "test".into(),
        };
        let count = Cell::new((0, 0, 0));
        let draw = |model: &Model| {
            model.1.begin(7, false);
            Scope::render_retained(model, &view, GlobalId::new(1), (), |scope| {
                scope.use_dimensions();
                let (dimensions, orientation, safe_area) = count.get();
                count.set((dimensions + 1, orientation, safe_area));
                Node::view()
            });
            Scope::render_retained(model, &view, GlobalId::new(2), (), |scope| {
                scope.use_orientation();
                let (dimensions, orientation, safe_area) = count.get();
                count.set((dimensions, orientation + 1, safe_area));
                Node::view()
            });
            Scope::render_retained(model, &view, GlobalId::new(3), (), |scope| {
                scope.use_safe_area();
                let (dimensions, orientation, safe_area) = count.get();
                count.set((dimensions, orientation, safe_area + 1));
                Node::view()
            });
        };
        let size = Dimensions::new(Extent::new(400.0, 800.0), 2.0);
        let mut pose = Orientation {
            screen: ScreenOrientation::Portrait,
            ..Orientation::default()
        };
        model.publish_viewport(7, ViewportSample::new(size, pose));
        draw(&model);
        pose.device = DeviceOrientation::LandscapeLeft;
        model.publish_viewport(7, ViewportSample::new(size, pose));
        draw(&model);
        assert_eq!(count.get(), (1, 2, 1));
        let keyboard = size.with_visible(Extent::new(400.0, 510.0));
        model.publish_viewport(7, ViewportSample::new(keyboard, pose));
        draw(&model);
        assert_eq!(count.get(), (2, 2, 1));
        model.publish_safe_area(7, SafeArea::from_window(Insets::new(59.0, 0.0, 34.0, 0.0)));
        draw(&model);
        assert_eq!(count.get(), (3, 2, 2));
    }
}
