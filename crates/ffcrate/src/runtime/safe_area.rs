use alloc::collections::BTreeMap;

use crate::{Edges, Insets, Model, SafeArea};

#[derive(Clone, Default)]
pub(crate) struct Measurements {
    // Only windows with no full viewport sample need a standalone entry.
    pub(crate) standalone: BTreeMap<u64, SafeArea>,
    #[cfg(all(feature = "dimensions", feature = "orientation"))]
    pub(crate) viewports: BTreeMap<u64, crate::runtime::viewport::ViewportHistory>,
}

impl Measurements {
    #[cfg(feature = "desktop")]
    pub(crate) fn remove(&mut self, window: u64) {
        self.standalone.remove(&window);
        self.viewports.remove(&window);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum MeasurementRead {
    SafeArea(u64, Option<SafeArea>),
    #[cfg(all(feature = "dimensions", feature = "orientation"))]
    Viewport(crate::runtime::viewport::ViewportRead),
}

impl MeasurementRead {
    pub(crate) fn matches(self, model: &Model) -> bool {
        match self {
            Self::SafeArea(window, value) => model.measured_safe_area(window) == value,
            #[cfg(all(feature = "dimensions", feature = "orientation"))]
            Self::Viewport(read) => read.matches(model),
        }
    }
}

impl Model {
    /// Read the current safe area without subscribing to unrelated geometry or orientation.
    pub fn safe_area(&self, window: u64) -> Option<SafeArea> {
        let value = self.measured_safe_area(window);
        self.1
            .observe_measurement(MeasurementRead::SafeArea(window, value));
        value
    }

    /// Publish a standalone safe-area measurement. If the window has a full
    /// viewport, amend its current dimensions in a single new revision.
    pub fn publish_safe_area(&mut self, window: u64, safe_area: SafeArea) -> bool {
        #[cfg(all(feature = "dimensions", feature = "orientation"))]
        if let Some(snapshot) = self.measured_viewport(window) {
            return self.publish_viewport(
                window,
                crate::ViewportSample::new(
                    snapshot.dimensions.with_safe_area_metrics(safe_area),
                    snapshot.orientation,
                ),
            );
        }
        if self.3.standalone.get(&window) == Some(&safe_area) {
            return false;
        }
        self.3.standalone.insert(window, safe_area);
        true
    }

    fn measured_safe_area(&self, window: u64) -> Option<SafeArea> {
        #[cfg(all(feature = "dimensions", feature = "orientation"))]
        if let Some(snapshot) = self.measured_viewport(window) {
            return Some(snapshot.safe_area());
        }
        self.3.standalone.get(&window).copied()
    }
}

impl From<Insets> for Edges {
    fn from(insets: Insets) -> Self {
        Self {
            top: insets.top(),
            right: insets.right(),
            bottom: insets.bottom(),
            left: insets.left(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GlobalId, Node, View, hooks::Scope};
    use core::cell::Cell;

    #[test]
    fn standalone_measurements_invalidate_only_their_own_window() {
        let mut model = Model::default();
        let view = View {
            window: 1,
            route: alloc::string::String::new(),
        };
        let draws = Cell::new(0);
        let render = |model: &Model, expected| {
            model.1.begin(view.window, false);
            Scope::render_retained(model, &view, GlobalId::new(9), (), |scope| {
                draws.set(draws.get() + 1);
                assert_eq!(scope.use_safe_area(), expected);
                Node::view()
            })
        };
        let safe = SafeArea::from_window(Insets::new(58.0, 0.0, 28.0, 0.0));
        render(&model, None);
        assert!(model.publish_safe_area(2, safe));
        render(&model, None);
        assert_eq!(draws.get(), 1);
        assert!(model.publish_safe_area(1, safe));
        assert!(!model.publish_safe_area(1, safe));
        render(&model, Some(safe));
        render(&model, Some(safe));
        assert_eq!(draws.get(), 2);
    }
}
