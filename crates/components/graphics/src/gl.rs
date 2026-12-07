use alloc::{
    format,
    string::{String, ToString},
    vec,
};
use ffcrate::{Node, Semantic};
use ffcrate_system::{Operation, Request, wire};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    /// x, y, z in clip space with a program-defined projection.
    pub position: [f32; 3],
    pub color: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlError {
    MissingId,
    Geometry,
    NonFinite,
    Shader,
    Frame,
}

#[derive(Clone, Copy, Debug)]
pub struct GlFrame {
    pub clear: [f32; 4],
    pub transform: [f32; 16],
}

impl Default for GlFrame {
    fn default() -> Self {
        Self {
            clear: [0.0, 0.0, 0.0, 0.0],
            transform: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
        }
    }
}

/// Shader sources follow the GLSL ES 1.00 interface. Use attributes
/// `a_position` and `a_color`, and the optional `u_transform` matrix.
#[derive(Clone, Copy, Debug)]
pub struct GlProgram<'a> {
    pub vertex: &'a str,
    pub fragment: &'a str,
}

impl Default for GlProgram<'_> {
    fn default() -> Self {
        Self {
            vertex: "attribute vec3 a_position; attribute vec4 a_color; uniform mat4 u_transform; varying vec4 v_color; void main() { gl_Position = u_transform * vec4(a_position, 1.0); v_color = a_color; }",
            fragment: "precision mediump float; varying vec4 v_color; void main() { gl_FragColor = v_color; }",
        }
    }
}

/// Retained native/DOM placement with host-owned GL resources. An application
/// supplies a triangle batch, then changes its transform independently of layout.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GlView(u64);

impl GlView {
    pub const fn new(id: u64) -> Result<Self, GlError> {
        if id == 0 {
            Err(GlError::MissingId)
        } else {
            Ok(Self(id))
        }
    }

    pub fn view(self) -> Node {
        Node::view()
            .key(self.0)
            .semantic(Semantic::VideoSurface(self.0))
            .accessible_name("GL surface")
    }

    pub fn upload(
        self,
        action: u64,
        vertices: &[Vertex],
        program: GlProgram<'_>,
    ) -> Result<Request, GlError> {
        if vertices.is_empty() || vertices.len() > 1536 || !vertices.len().is_multiple_of(3) {
            return Err(GlError::Geometry);
        }
        if [program.vertex, program.fragment]
            .iter()
            .any(|source| source.is_empty() || source.len() > 4096 || source.contains('\0'))
        {
            return Err(GlError::Shader);
        }
        let mut bytes = alloc::vec::Vec::with_capacity(vertices.len() * 28);
        for vertex in vertices {
            for value in vertex.position.into_iter().chain(vertex.color) {
                if !value.is_finite() {
                    return Err(GlError::NonFinite);
                }
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        Ok(Request::new(
            action,
            Operation::GlSurface,
            vec![
                self.0.to_string(),
                "upload".into(),
                String::from(program.vertex),
                String::from(program.fragment),
                wire::hex(&bytes),
            ],
        ))
    }

    pub fn draw(self, action: u64, frame: GlFrame) -> Result<Request, GlError> {
        if frame.clear.iter().any(|value| !(0.0..=1.0).contains(value))
            || frame.transform.iter().any(|value| !value.is_finite())
        {
            return Err(GlError::Frame);
        }
        let data = frame
            .clear
            .into_iter()
            .chain(frame.transform)
            .map(|value| format!("{value}"))
            .collect::<alloc::vec::Vec<_>>()
            .join(",");
        Ok(Request::new(
            action,
            Operation::GlSurface,
            vec![self.0.to_string(), "draw".into(), data],
        ))
    }

    pub fn close(self, action: u64) -> Request {
        Request::new(
            action,
            Operation::GlSurface,
            vec![self.0.to_string(), "close".into()],
        )
    }
}
