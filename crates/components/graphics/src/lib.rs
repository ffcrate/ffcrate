//! Composable glass surfaces and portable, regular-topology color meshes.
#![no_std]

extern crate alloc;

mod gl;
mod mesh;
pub use gl::{GlError, GlFrame, GlProgram, GlView, Vertex};
pub use mesh::{ControlPoint, MeshError, MeshGradient};

use ffcrate::{Color, LinearGradient, Node};

/// A backdrop-blurred, tinted surface. Children receive normal layout and input.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassEffect {
    pub blur: f32,
    pub radius: f32,
    pub tint: Color,
    pub edge: Color,
    pub highlight: Color,
}

impl GlassEffect {
    pub const fn new(tint: Color) -> Self {
        Self {
            blur: 20.0,
            radius: 16.0,
            tint,
            edge: Color::rgba(255, 255, 255, 88),
            highlight: Color::rgba(255, 255, 255, 58),
        }
    }

    pub fn view(self) -> Node {
        Node::view()
            .radius(self.radius)
            .backdrop_blur(self.blur)
            .background(self.tint)
            .border(self.edge)
            .gradient(LinearGradient::new([
                self.highlight,
                self.highlight.with_alpha(0),
            ]))
            .clip_children()
    }
}
