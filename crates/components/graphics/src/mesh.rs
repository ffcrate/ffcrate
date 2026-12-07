use alloc::{vec, vec::Vec};
use ffcrate::{Color, Drawing, Graphic, Node, Point, Size, image::Image};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlPoint {
    pub position: Point,
    pub color: Color,
}

impl ControlPoint {
    pub const fn new(x: f32, y: f32, color: Color) -> Self {
        Self {
            position: Point::new(x, y),
            color,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeshError {
    Dimensions,
    PointOutside,
    OpenEdge,
    FoldedCell,
}

/// A rectangular topology with movable control points in the unit square.
/// Pin the outside rows and columns to the corresponding rectangle edges.
pub struct MeshGradient {
    columns: usize,
    points: Vec<ControlPoint>,
}

impl MeshGradient {
    pub fn new(columns: usize, rows: usize, points: Vec<ControlPoint>) -> Result<Self, MeshError> {
        if !(2..=32).contains(&columns)
            || !(2..=32).contains(&rows)
            || points.len() != columns * rows
        {
            return Err(MeshError::Dimensions);
        }
        for (index, point) in points.iter().enumerate() {
            let Point { x, y } = point.position;
            if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
                return Err(MeshError::PointOutside);
            }
            let (row, column) = (index / columns, index % columns);
            if (row == 0 && y != 0.0)
                || (row + 1 == rows && y != 1.0)
                || (column == 0 && x != 0.0)
                || (column + 1 == columns && x != 1.0)
            {
                return Err(MeshError::OpenEdge);
            }
        }
        let mesh = Self { columns, points };
        for cell in mesh.cells() {
            for corner in 0..4 {
                if cross(
                    cell[corner].position,
                    cell[(corner + 1) % 4].position,
                    cell[(corner + 2) % 4].position,
                ) <= 0.0
                {
                    return Err(MeshError::FoldedCell);
                }
            }
        }
        Ok(mesh)
    }

    fn cells(&self) -> impl Iterator<Item = [ControlPoint; 4]> + '_ {
        (0..self.points.len() - self.columns).filter_map(|index| {
            (index % self.columns + 1 < self.columns).then(|| {
                [
                    self.points[index],
                    self.points[index + 1],
                    self.points[index + self.columns + 1],
                    self.points[index + self.columns],
                ]
            })
        })
    }

    /// Vector preview shared by DOM and native hosts. Resolution determines the number
    /// of subdivisions along an edge of each patch. Cache view geometry for static meshes.
    pub fn view(&self, size: Size, subdivisions: u8) -> Node {
        let steps = usize::from(subdivisions.clamp(1, if self.points.len() > 64 { 8 } else { 32 }));
        let mut shapes = Vec::new();
        let size = Size::new(size.width.max(1.0), size.height.max(1.0));
        let scale = |p: Point| Point::new(p.x * size.width, p.y * size.height);
        for cell in self.cells() {
            for row in 0..steps {
                for col in 0..steps {
                    let u = col as f32 / steps as f32;
                    let v = row as f32 / steps as f32;
                    let delta = 1.0 / steps as f32;
                    let point = |u, v| scale(position(cell, u, v));
                    let rgba = color(cell, u + delta / 2.0, v + delta / 2.0);
                    shapes.push(Graphic::polygon(
                        [
                            point(u, v),
                            point(u + delta, v),
                            point(u + delta, v + delta),
                            point(u, v + delta),
                        ],
                        rgba,
                        None,
                    ));
                }
            }
        }
        Node::drawing(Drawing::new(size, shapes))
    }

    /// Sample each pixel using the inverse of the patch's bilinear position map.
    pub fn rasterize(&self, width: u32, height: u32) -> Result<Image, MeshError> {
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 4_194_304 {
            return Err(MeshError::Dimensions);
        }
        let mut pixels = vec![0; width as usize * height as usize * 4];
        for cell in self.cells() {
            let positions = cell.map(|point| point.position);
            let x = positions.map(|point| point.x * width as f32);
            let y = positions.map(|point| point.y * height as f32);
            let min = |values: [f32; 4]| values.into_iter().fold(f32::INFINITY, f32::min) as u32;
            let max = |values: [f32; 4]| {
                (values.into_iter().fold(0.0, f32::max) as u32).saturating_add(1)
            };
            for row in min(y)..max(y).min(height) {
                for col in min(x)..max(x).min(width) {
                    let point = Point::new(
                        (col as f32 + 0.5) / width as f32,
                        (row as f32 + 0.5) / height as f32,
                    );
                    if (0..4).any(|corner| {
                        cross(positions[corner], positions[(corner + 1) % 4], point) < -1e-8
                    }) {
                        continue;
                    }
                    let (u, v) = coordinates(cell, point);
                    let Color { r, g, b, a } = color(cell, u, v);
                    let offset = (row as usize * width as usize + col as usize) * 4;
                    pixels[offset..offset + 4].copy_from_slice(&[r, g, b, a]);
                }
            }
        }
        Image::rgba(width, height, pixels).map_err(|_| MeshError::Dimensions)
    }
}

fn cross(a: Point, b: Point, c: Point) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn position(cell: [ControlPoint; 4], u: f32, v: f32) -> Point {
    let [a, b, c, d] = cell.map(|point| point.position);
    let coordinate =
        |a: f32, b: f32, c: f32, d: f32| (a + (b - a) * u) * (1.0 - v) + (d + (c - d) * u) * v;
    Point::new(
        coordinate(a.x, b.x, c.x, d.x),
        coordinate(a.y, b.y, c.y, d.y),
    )
}

fn coordinates(cell: [ControlPoint; 4], point: Point) -> (f32, f32) {
    let [a, b, c, d] = cell.map(|point| point.position);
    let (mut u, mut v) = (0.5, 0.5);
    for _ in 0..16 {
        let evaluated = position(cell, u, v);
        let (x, y) = (evaluated.x - point.x, evaluated.y - point.y);
        if x.abs().max(y.abs()) < 1e-7 {
            break;
        }
        let du = Point::new(
            (b.x - a.x) * (1.0 - v) + (c.x - d.x) * v,
            (b.y - a.y) * (1.0 - v) + (c.y - d.y) * v,
        );
        let dv = Point::new(
            (d.x - a.x) * (1.0 - u) + (c.x - b.x) * u,
            (d.y - a.y) * (1.0 - u) + (c.y - b.y) * u,
        );
        let determinant = du.x * dv.y - du.y * dv.x;
        if determinant.abs() < f32::EPSILON * f32::EPSILON {
            break;
        }
        u = (u - (x * dv.y - y * dv.x) / determinant).clamp(0.0, 1.0);
        v = (v - (du.x * y - du.y * x) / determinant).clamp(0.0, 1.0);
    }
    (u, v)
}

fn color(cell: [ControlPoint; 4], u: f32, v: f32) -> Color {
    let weights = [(1.0 - u) * (1.0 - v), u * (1.0 - v), u * v, (1.0 - u) * v];
    let mut summed = [0.0; 4];
    for (point, weight) in cell.into_iter().zip(weights) {
        let Color { r, g, b, a } = point.color;
        let alpha = f32::from(a) * weight;
        for (out, channel) in summed[..3].iter_mut().zip([r, g, b]) {
            *out += f32::from(channel) * alpha;
        }
        summed[3] += alpha;
    }
    let rounded = |value: f32| (value + 0.5) as u8;
    let alpha = summed[3];
    if alpha == 0.0 {
        return Color::rgba(0, 0, 0, 0);
    }
    Color::rgba(
        rounded(summed[0] / alpha),
        rounded(summed[1] / alpha),
        rounded(summed[2] / alpha),
        rounded(alpha),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolates_opaque_and_transparent_colors_without_color_leaking() {
        let left = Color::rgba(255, 0, 0, 255);
        let right = Color::rgba(0, 0, 255, 0);
        let mesh = MeshGradient::new(
            2,
            2,
            vec![
                ControlPoint::new(0.0, 0.0, left),
                ControlPoint::new(1.0, 0.0, right),
                ControlPoint::new(0.0, 1.0, left),
                ControlPoint::new(1.0, 1.0, right),
            ],
        )
        .unwrap();
        assert_eq!(mesh.rasterize(1, 1).unwrap().pixels(), &[255, 0, 0, 128]);
    }

    #[test]
    fn fills_warped_patches_and_rejects_reversed_order() {
        let mut points = Vec::new();
        for row in 0..3 {
            for column in 0..3 {
                points.push(ControlPoint::new(
                    column as f32 * 0.5,
                    row as f32 * 0.5,
                    Color::rgb(7, 9, 13),
                ));
            }
        }
        points[4].position = Point::new(0.62, 0.41);
        let image = MeshGradient::new(3, 3, points.clone())
            .unwrap()
            .rasterize(31, 33)
            .unwrap();
        assert!(
            image
                .pixels()
                .chunks_exact(4)
                .all(|pixel| pixel == [7, 9, 13, 255])
        );
        points[4].position = Point::new(1.0, 1.0);
        assert!(matches!(
            MeshGradient::new(3, 3, points),
            Err(MeshError::FoldedCell)
        ));
    }
}
