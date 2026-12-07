use alloc::{format, string::ToString, vec::Vec};

use ffcrate::{Graphic, Point, Rect, Stroke};

use super::*;
use crate::{
    Scale,
    cartesian::clip_polygon,
    geometry::dot,
    scales::{Extent, number, sin_cos},
};

impl GeoMap<'_> {
    pub(super) fn draw(&self, frame: &mut ChartFrame) {
        let mut longitudes = Extent::default();
        let mut latitudes = Extent::default();
        let mut values = Extent::default();
        for area in self.areas {
            values.add(area.value, Scale::Linear);
            for point in area.polygon {
                longitudes.add(point.longitude, Scale::Linear);
                latitudes.add(point.latitude, Scale::Linear);
            }
        }
        for marker in self.markers {
            longitudes.add(marker.point.longitude, Scale::Linear);
            latitudes.add(marker.point.latitude, Scale::Linear);
        }
        let longitude = self
            .longitude
            .unwrap_or_else(|| longitudes.domain(Scale::Linear));
        let latitude = self
            .latitude
            .unwrap_or_else(|| latitudes.domain(Scale::Linear));
        let values = values.domain(Scale::Linear);
        let bounds = fit(frame, longitude.span(), latitude.span());
        frame.plot = bounds;
        let point = |point: GeoPoint| {
            let x = Scale::Linear
                .unit(longitude, point.longitude)?
                .clamp(-1e5, 1e5) as f32;
            let y = Scale::Linear
                .unit(latitude, point.latitude)?
                .clamp(-1e5, 1e5) as f32;
            Some(Point::new(
                bounds.x + bounds.width * x,
                bounds.y + bounds.height * (1.0 - y),
            ))
        };
        for area in self.areas {
            let shape: Vec<_> = area.polygon.iter().copied().filter_map(point).collect();
            if shape.len() != area.polygon.len() {
                continue;
            }
            let shape = clip_polygon(bounds, shape);
            if shape.len() < 3 {
                continue;
            }
            let weight = Scale::Linear
                .unit(values, area.value)
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
            let ink =
                frame.colors.series[0].mix(frame.colors.background, 0.77 * (1.0 - weight as f32));
            frame.push(Graphic::polygon(
                shape.iter().copied(),
                ink,
                Some(Stroke::new(frame.colors.background, 1.3)),
            ));
            let at = centroid(&shape);
            target(
                frame,
                MarkId::new(0, area.id),
                "Areas",
                area.name,
                number(area.value),
                at,
                ink,
                Region::Shape(shape),
            );
        }
        for marker in self.markers {
            if let Some(at) = point(marker.point).filter(|point| bounds.contains(*point)) {
                let ink = frame.colors.series[1];
                frame.push(dot(at, 4.5, ink));
                target(
                    frame,
                    MarkId::new(1, marker.id),
                    "Locations",
                    marker.name,
                    number(marker.value),
                    at,
                    ink,
                    Region::Point(9.0),
                );
            }
        }
    }

    pub(super) fn rows(&self, output: &mut Vec<DataRow>) {
        for area in self.areas {
            output.push(DataRow::new(
                "Areas",
                area.name,
                area.value.to_string(),
                format!("{} vertices", area.polygon.len()),
            ));
        }
        for marker in self.markers {
            output.push(DataRow::new(
                "Locations",
                marker.name,
                marker.value.to_string(),
                format!("{}, {}", marker.point.latitude, marker.point.longitude),
            ));
        }
    }
}

impl Surface<'_> {
    pub(super) fn draw(&self, frame: &mut ChartFrame) {
        if self.faces.is_empty() {
            return;
        }
        let mut domains = [Extent::default(); 3];
        for vertex in self.vertices {
            for (extent, value) in domains.iter_mut().zip([vertex.x, vertex.y, vertex.z]) {
                extent.add(value, Scale::Linear);
            }
        }
        let values = domains.map(|extent| extent.domain(Scale::Linear));
        let (sin, cos) = sin_cos(self.azimuth);
        let (elevation, up) = sin_cos(self.elevation);
        let mut horizontal = Extent::default();
        let mut vertical = Extent::default();
        let vertices: Vec<_> = self
            .vertices
            .iter()
            .map(|vertex| {
                let unit = |axis, value| {
                    Scale::Linear
                        .unit(values[axis], value)
                        .map(|n| (n - 0.5) as f32)
                };
                let (x, y, z) = (unit(0, vertex.x)?, unit(1, vertex.y)?, unit(2, vertex.z)?);
                let side = cos * x - sin * y;
                let forward = sin * x + cos * y;
                let height = forward * elevation + z * up;
                let depth = forward * up - z * elevation;
                horizontal.add(f64::from(side), Scale::Linear);
                vertical.add(f64::from(height), Scale::Linear);
                Some((side, height, depth, z))
            })
            .collect();
        let mut faces = Vec::new();
        for (id, triangle) in self.faces.iter().enumerate() {
            let [Some(a), Some(b), Some(c)] = triangle
                .0
                .map(|index| vertices.get(index).copied().flatten())
            else {
                continue;
            };
            faces.push((id, (a.2 + b.2 + c.2) / 3., [a, b, c]));
        }
        faces.sort_unstable_by(|a, b| a.1.total_cmp(&b.1));
        let (x, y) = (
            horizontal.domain(Scale::Linear),
            vertical.domain(Scale::Linear),
        );
        let bounds = fit(frame, x.span(), y.span());
        frame.plot = bounds;
        for (id, _, face) in faces {
            let points = face.map(|(side, height, ..)| {
                let x = ((f64::from(side) - x.min()) / x.span()) as f32;
                let y = ((f64::from(height) - y.min()) / y.span()) as f32;
                Point::new(
                    bounds.x + x * bounds.width,
                    bounds.y + (1.0 - y) * bounds.height,
                )
            });
            let height =
                (face.iter().map(|vertex| vertex.3).sum::<f32>() / 3. + 0.5).clamp(0.0, 1.0);
            let ink = frame.colors.series[0].mix(frame.colors.series[1], height);
            frame.push(Graphic::polygon(
                points,
                ink,
                Some(Stroke::new(frame.colors.grid, 0.8)),
            ));
            let at = centroid(&points);
            target(
                frame,
                MarkId::new(0, id as u64),
                "Surface",
                format!("Face {}", id + 1),
                number(values[2].min() + values[2].span() * f64::from(height)),
                at,
                ink,
                Region::Shape(points.into()),
            );
        }
    }

    pub(super) fn rows(&self, output: &mut Vec<DataRow>) {
        for (i, vertex) in self.vertices.iter().enumerate() {
            output.push(DataRow::new(
                "Vertices",
                format!("{}", i + 1),
                vertex.z.to_string(),
                format!("X {}, Y {}", vertex.x, vertex.y),
            ));
        }
    }
}

fn fit(frame: &ChartFrame, width: f64, height: f64) -> Rect {
    let sw = f64::from(frame.size.width - 18.0) / width;
    let sh = f64::from(frame.size.height - 18.0) / height;
    let scale = sw.min(sh);
    let width = (width * scale) as f32;
    let height = (height * scale) as f32;
    Rect::new(
        (frame.size.width - width) / 2.0,
        (frame.size.height - height) / 2.0,
        width,
        height,
    )
}

fn centroid(points: &[Point]) -> Point {
    let (x, y) = points
        .iter()
        .fold((0.0, 0.0), |(x, y), p| (x + p.x, y + p.y));
    Point::new(x / points.len() as f32, y / points.len() as f32)
}
