#![no_std]
//! Logical insets for a window and the remaining safe area at a content root.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    top: f32,
    right: f32,
    bottom: f32,
    left: f32,
}

impl Insets {
    pub const ZERO: Self = Self {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    };

    pub fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top: length(top),
            right: length(right),
            bottom: length(bottom),
            left: length(left),
        }
    }

    pub const fn top(self) -> f32 {
        self.top
    }
    pub const fn right(self) -> f32 {
        self.right
    }
    pub const fn bottom(self) -> f32 {
        self.bottom
    }
    pub const fn left(self) -> f32 {
        self.left
    }

    /// Shrink a logical extent by these insets, saturating at zero.
    pub fn inset_size(self, width: f32, height: f32) -> (f32, f32) {
        (
            length(length(width) - self.left - self.right),
            length(length(height) - self.top - self.bottom),
        )
    }
}

/// The remaining insets around the current content root and the original
/// system insets in window coordinates. Keyboard occlusion is measured
/// separately as part of the visual viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SafeArea {
    insets: Insets,
    system: Insets,
}

impl SafeArea {
    pub const ZERO: Self = Self::new(Insets::ZERO, Insets::ZERO);

    pub const fn new(insets: Insets, system: Insets) -> Self {
        Self { insets, system }
    }

    /// Use when the content root covers the entire window.
    pub const fn from_window(system: Insets) -> Self {
        Self::new(system, system)
    }

    pub const fn insets(self) -> Insets {
        self.insets
    }

    pub const fn system_insets(self) -> Insets {
        self.system
    }

    pub const fn with_insets(mut self, insets: Insets) -> Self {
        self.insets = insets;
        self
    }

    pub const fn with_system_insets(mut self, system: Insets) -> Self {
        self.system = system;
        self
    }

    /// Account for padding or clipping already applied by a parent.
    pub fn consume(self, used: Insets) -> Self {
        let insets = self.insets;
        self.with_insets(Insets::new(
            insets.top - used.top,
            insets.right - used.right,
            insets.bottom - used.bottom,
            insets.left - used.left,
        ))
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
    fn a_nested_root_consumes_only_its_local_insets() {
        let window = Insets::new(59.0, 2.0, 34.0, 4.0);
        let root = SafeArea::from_window(window).consume(Insets::new(59.0, 9.0, 0.0, 1.0));
        assert_eq!(root.insets(), Insets::new(0.0, 0.0, 34.0, 3.0));
        assert_eq!(root.system_insets(), window);
        assert_eq!(root.insets().inset_size(390.0, 780.0), (387.0, 746.0));
    }

    #[test]
    fn invalid_values_and_overconsumption_saturate_to_zero() {
        let insets = Insets::new(f32::NAN, -1.0, f32::INFINITY, 30.0);
        assert_eq!(insets, Insets::new(0.0, 0.0, 0.0, 30.0));
        assert_eq!(insets.inset_size(10.0, 100.0), (0.0, 100.0));
    }
}
