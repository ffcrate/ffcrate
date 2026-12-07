#![no_std]
//! Measurements in the current coordinates of a host window.

pub use ffcrate_safe_area::{Insets, SafeArea};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extent {
    width: f32,
    height: f32,
}

impl Extent {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            width: length(width),
            height: length(height),
        }
    }

    pub const fn width(self) -> f32 {
        self.width
    }
    pub const fn height(self) -> f32 {
        self.height
    }

    pub fn inset(self, edges: Insets) -> Self {
        let (width, height) = edges.inset_size(self.width, self.height);
        Self::new(width, height)
    }

    /// Return the shape of this rectangle, independently of sensor or screen orientation.
    pub fn landscape(self) -> Option<bool> {
        (self.width > 0.0 && self.height > 0.0 && (self.width - self.height).abs() > 0.5)
            .then_some(self.width > self.height)
    }
}

/// A measurement set sampled by one host layout. All sizes are logical points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dimensions {
    window: Extent,
    root: Extent,
    screen: Option<Extent>,
    visible: Extent,
    safe_area: SafeArea,
    scale: f32,
}

impl Dimensions {
    pub fn new(window: Extent, scale: f32) -> Self {
        Self {
            window,
            root: window,
            screen: None,
            visible: window,
            safe_area: SafeArea::ZERO,
            scale: if scale.is_finite() && scale > 0.0 {
                scale
            } else {
                1.0
            },
        }
    }

    pub fn with_root(mut self, root: Extent) -> Self {
        self.root = root;
        self
    }
    pub fn with_screen(mut self, screen: Extent) -> Self {
        self.screen = Some(screen);
        self
    }
    /// Size of the visual viewport when it differs from the layout window.
    pub fn with_visible(mut self, visible: Extent) -> Self {
        self.visible = visible;
        self
    }
    pub fn with_safe_area(mut self, insets: Insets) -> Self {
        self.safe_area = self.safe_area.with_insets(insets);
        self
    }
    pub fn with_system_insets(mut self, insets: Insets) -> Self {
        self.safe_area = self.safe_area.with_system_insets(insets);
        self
    }
    pub const fn with_safe_area_metrics(mut self, safe_area: SafeArea) -> Self {
        self.safe_area = safe_area;
        self
    }

    pub const fn window(self) -> Extent {
        self.window
    }
    pub const fn root(self) -> Extent {
        self.root
    }
    pub const fn screen(self) -> Option<Extent> {
        self.screen
    }
    pub const fn visible(self) -> Extent {
        self.visible
    }
    pub const fn safe_area(self) -> Insets {
        self.safe_area.insets()
    }
    /// Insets in window coordinates, including ones already consumed by the root.
    pub const fn system_insets(self) -> Insets {
        self.safe_area.system_insets()
    }
    pub const fn safe_area_metrics(self) -> SafeArea {
        self.safe_area
    }
    pub fn content(self) -> Extent {
        self.root.inset(self.safe_area())
    }
    pub const fn scale(self) -> f32 {
        self.scale
    }
    pub fn window_pixels(self) -> Extent {
        Extent::new(
            self.window.width * self.scale,
            self.window.height * self.scale,
        )
    }
}

fn length(value: f32) -> f32 {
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
    fn consumed_system_insets_are_distinct_from_the_remaining_safe_area() {
        let dims = Dimensions::new(Extent::new(393.0, 852.0), 3.0)
            .with_root(Extent::new(393.0, 793.0))
            .with_system_insets(Insets::new(59.0, 0.0, 34.0, 0.0))
            .with_safe_area(Insets::new(0.0, 0.0, 34.0, 0.0));
        assert_eq!(dims.content(), Extent::new(393.0, 759.0));
        assert_eq!(dims.window_pixels(), Extent::new(1179.0, 2556.0));
        assert_eq!(dims.system_insets().top(), 59.0);
    }
}
