#![no_std]
//! Declarative procedural materials for FFCrate renderers.
//!
//! Built-ins share a small uniform layout in `native/materials.metal`. Each
//! effect receives normalized coordinates and a resolved playback time. Add
//! effects there with a corresponding `Effect` and a representative palette in
//! Storybook. Keep drawing and hit-testing data in the host's scene.

/// A procedural fill applied inside the bounds of a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Effect {
    /// A diagonal highlight and soft reflection for interactive controls.
    Sheen,
    /// Colored, diffused light for translucent surfaces.
    Glass,
    /// Orbital paths with moving points of light.
    Orbits,
    /// Soft, overlapping ribbons of light.
    Aurora,
    /// Brushed metal with a diagonal, softly tinted specular reflection.
    Foil,
    /// An elliptical light with transparent edges.
    Glow,
    /// A short-range field of tiny moving glints over a transparent surface.
    Dust,
}

/// Outcome of painting a material in a renderer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawStatus {
    /// The backend cannot render this material. The caller paints its fallback.
    #[default]
    Unavailable,
    /// The first frame is pending. The caller paints its fallback for now.
    Pending,
    /// The previous frame was drawn while a newer frame is pending.
    Drawing,
    /// The requested frame was drawn, or its bounds are fully clipped.
    Ready,
}

/// An sRGB material palette, intensity and playback speed.
///
/// Color components are non-premultiplied RGBA values from 0 to 1. A positive
/// speed plays the effect forward, a negative speed reverses it, and zero
/// holds the last displayed phase, starting at zero for a new material.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub effect: Effect,
    pub primary: [f32; 4],
    pub secondary: [f32; 4],
    pub strength: f32,
    pub speed: f32,
}

impl Material {
    pub const fn new(effect: Effect, primary: [f32; 4], secondary: [f32; 4]) -> Self {
        Self {
            effect,
            primary,
            secondary,
            strength: 1.0,
            speed: 0.0,
        }
    }

    /// Set the intensity of the additional lighting from 0 to 2.
    pub const fn strength(mut self, strength: f32) -> Self {
        self.strength = strength;
        self
    }

    /// Set the playback rate relative to the effect's authored rate.
    pub const fn speed(mut self, speed: f32) -> Self {
        self.speed = speed;
        self
    }
}

#[cfg(all(feature = "metal", target_os = "macos"))]
mod metal {
    use core::ffi::c_void;

    use super::{DrawStatus, Material};

    const SOURCE: &[u8] = include_bytes!("../native/materials.metal");

    unsafe extern "C" {
        fn ffcrate_shader_draw_cg(
            context: *mut c_void,
            bounds: *const f32,
            corner_radius: f32,
            effect: u32,
            primary: *const f32,
            secondary: *const f32,
            strength: f32,
            instance: u64,
            elapsed_seconds: f32,
            opacity: f32,
            source: *const u8,
            source_size: usize,
        ) -> u8;
        fn ffcrate_shader_redraw_epoch() -> u64;
    }

    /// Draw the most recent available material image into a CoreGraphics context.
    ///
    /// A missing image schedules work asynchronously and reports the state
    /// through `DrawStatus`. Pass the resolved material time in seconds,
    /// including any playback rate or pause. Use zero for shared static
    /// materials. Give each animated material a unique, stable nonzero
    /// instance so it can keep its own image through playback changes.
    ///
    /// # Safety
    ///
    /// A non-null context must point to a live `CGContext` that can be used on
    /// the calling thread. Null uses the current AppKit graphics context.
    pub unsafe fn paint_core_graphics(
        context: *mut c_void,
        bounds: [f32; 4],
        corner_radius: f32,
        material: Material,
        instance: u64,
        elapsed_seconds: f32,
        opacity: f32,
    ) -> DrawStatus {
        // The native bridge copies all frame parameters before returning and
        // only retains the static shader source while it compiles.
        let status = unsafe {
            ffcrate_shader_draw_cg(
                context,
                bounds.as_ptr(),
                corner_radius,
                material.effect as u32,
                material.primary.as_ptr(),
                material.secondary.as_ptr(),
                material.strength,
                instance,
                elapsed_seconds,
                opacity,
                SOURCE.as_ptr(),
                SOURCE.len(),
            )
        };
        match status {
            1 => DrawStatus::Pending,
            2 => DrawStatus::Drawing,
            3 => DrawStatus::Ready,
            _ => DrawStatus::Unavailable,
        }
    }

    /// Changes when the renderer becomes ready or publishes a material image.
    pub fn redraw_epoch() -> u64 {
        unsafe { ffcrate_shader_redraw_epoch() }
    }
}

#[cfg(all(feature = "metal", target_os = "macos"))]
pub use metal::{paint_core_graphics, redraw_epoch};

#[cfg(test)]
mod tests {
    use super::{Effect, Material};

    #[test]
    fn material_motion_is_opt_in_and_palette_survives_configuration() {
        let primary = [0.12, 0.08, 0.19, 1.0];
        let secondary = [0.23, 0.31, 0.45, 0.85];
        let material = Material::new(Effect::Orbits, primary, secondary);
        assert_eq!(material.speed, 0.0);
        assert_eq!(material.strength, 1.0);

        let animated = material.speed(-0.4).strength(1.5);
        assert_eq!(animated.effect, Effect::Orbits);
        assert_eq!(animated.primary, primary);
        assert_eq!(animated.secondary, secondary);
        assert_eq!(animated.speed, -0.4);
        assert_eq!(animated.strength, 1.5);
    }
}
