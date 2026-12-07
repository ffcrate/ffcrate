//! Web Mercator with application-configured tiles and local overlays.

use ffcrate::{Align, Node, Point, Rect, Size};
use std::f64::consts::PI;

const LIMIT: f64 = 85.051_128_779_806_6;
const TILE: f64 = 256.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coordinate {
    latitude: f64,
    longitude: f64,
}

impl Coordinate {
    pub fn new(latitude: f64, longitude: f64) -> Option<Self> {
        if !(-90.0..=90.0).contains(&latitude) || !longitude.is_finite() {
            return None;
        }
        Some(Self {
            latitude,
            longitude: (longitude + 180.0).rem_euclid(360.0) - 180.0,
        })
    }
    pub const fn latitude(self) -> f64 {
        self.latitude
    }
    pub const fn longitude(self) -> f64 {
        self.longitude
    }

    fn project(self) -> (f64, f64) {
        let lat = self.latitude.clamp(-LIMIT, LIMIT).to_radians();
        (
            (self.longitude + 180.0) / 360.0,
            (1.0 - lat.tan().asinh() / PI) / 2.0,
        )
    }

    fn unproject(x: f64, y: f64) -> Self {
        Self::new(
            (PI * (1.0 - 2.0 * y.clamp(0.0, 1.0)))
                .sinh()
                .atan()
                .to_degrees(),
            x * 360.0 - 180.0,
        )
        .unwrap()
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Tile {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub tile: Tile,
    pub frame: Rect,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    center: Coordinate,
    zoom: f64,
    size: Size,
}

impl Viewport {
    pub fn new(center: Coordinate, zoom: f64, size: Size) -> Option<Self> {
        if !zoom.is_finite()
            || !(1.0..=16_384.0).contains(&size.width)
            || !(1.0..=16_384.0).contains(&size.height)
        {
            return None;
        }
        Some(Self {
            center,
            zoom: zoom.clamp(0.0, 22.0),
            size,
        })
    }

    pub const fn center(self) -> Coordinate {
        self.center
    }
    pub const fn zoom(self) -> f64 {
        self.zoom
    }
    pub const fn size(self) -> Size {
        self.size
    }

    pub fn pan(self, delta: Point) -> Self {
        if !delta.x.is_finite() || !delta.y.is_finite() {
            return self;
        }
        let (x, y) = self.center.project();
        let scale = TILE * self.zoom.exp2();
        Self {
            center: Coordinate::unproject(x - delta.x as f64 / scale, y - delta.y as f64 / scale),
            ..self
        }
    }

    pub fn zoom_at(self, zoom: f64, cursor: Point) -> Self {
        if !zoom.is_finite() || !cursor.x.is_finite() || !cursor.y.is_finite() {
            return self;
        }
        let zoom = zoom.clamp(0.0, 22.0);
        let factor = (self.zoom - zoom).exp2();
        let delta = Point::new(
            ((cursor.x - self.size.width / 2.0) as f64 * (factor - 1.0)) as f32,
            ((cursor.y - self.size.height / 2.0) as f64 * (factor - 1.0)) as f32,
        );
        Self {
            zoom,
            ..self.pan(delta)
        }
    }

    pub fn point(self, coordinate: Coordinate) -> Point {
        let (x, y) = coordinate.project();
        let (cx, cy) = self.center.project();
        let scale = TILE * self.zoom.exp2();
        let dx = (x - cx + 0.5).rem_euclid(1.0) - 0.5;
        Point::new(
            self.size.width / 2.0 + (dx * scale) as f32,
            self.size.height / 2.0 + ((y - cy) * scale) as f32,
        )
    }

    pub fn coordinate_at(self, point: Point) -> Option<Coordinate> {
        if !point.x.is_finite() || !point.y.is_finite() {
            return None;
        }
        let (x, y) = self.center.project();
        let scale = TILE * self.zoom.exp2();
        Some(Coordinate::unproject(
            x + f64::from(point.x - self.size.width / 2.0) / scale,
            y + f64::from(point.y - self.size.height / 2.0) / scale,
        ))
    }

    pub fn tiles(self) -> Vec<Placement> {
        let z = self.zoom.floor() as u8;
        let count = 1_i64 << z;
        let scale = TILE * (self.zoom - z as f64).exp2();
        let (x, y) = self.center.project();
        let left = x * count as f64 - self.size.width as f64 / scale / 2.0;
        let top = y * count as f64 - self.size.height as f64 / scale / 2.0;
        let right = left + self.size.width as f64 / scale;
        let bottom = top + self.size.height as f64 / scale;
        let mut out = Vec::new();
        for row in (top.floor() as i64).max(0)..(bottom.ceil() as i64).min(count) {
            for column in left.floor() as i64..right.ceil() as i64 {
                out.push(Placement {
                    tile: Tile {
                        z,
                        x: column.rem_euclid(count) as u32,
                        y: row as u32,
                    },
                    frame: Rect::new(
                        ((column as f64 - left) * scale) as f32,
                        ((row as f64 - top) * scale) as f32,
                        scale as f32,
                        scale as f32,
                    ),
                });
            }
        }
        out
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Tiles {
    template: String,
    attribution: String,
}

impl Tiles {
    pub fn new(template: impl Into<String>, attribution: impl Into<String>) -> Option<Self> {
        let template = template.into();
        let attribution = attribution.into();
        if (!template.starts_with("https://") && !template.starts_with('/'))
            || template.starts_with("//")
            || template.chars().any(char::is_control)
            || !["{z}", "{x}", "{y}"]
                .iter()
                .all(|slot| template.contains(slot))
            || attribution.trim().is_empty()
        {
            return None;
        }
        Some(Self {
            template,
            attribution,
        })
    }

    pub fn url(&self, tile: Tile) -> String {
        self.template
            .replace("{z}", &tile.z.to_string())
            .replace("{x}", &tile.x.to_string())
            .replace("{y}", &tile.y.to_string())
    }
    pub fn attribution(&self) -> &str {
        &self.attribution
    }

    /// Render a clipped map viewport with caller-owned marker nodes and visible attribution.
    pub fn view(&self, viewport: Viewport, markers: impl IntoIterator<Item = Marker>) -> Node {
        let tiles =
            tile_nodes(viewport, self).map(|(frame, node)| node.translate(frame.x, frame.y));
        let markers = markers.into_iter().filter_map(|marker| {
            let point = viewport.point(marker.coordinate);
            let area = Rect::new(
                point.x - marker.size.width / 2.0,
                point.y - marker.size.height,
                marker.size.width,
                marker.size.height,
            );
            let size = viewport.size();
            (area.x + area.width > 0.0
                && area.y + area.height > 0.0
                && area.x < size.width
                && area.y < size.height)
                .then(|| {
                    marker
                        .node
                        .width(area.width)
                        .height(area.height)
                        .translate(area.x, area.y)
                })
        });
        Node::column()
            .gap(4.0)
            .child(
                Node::stack()
                    .align(Align::Start)
                    .width(viewport.size.width)
                    .height(viewport.size.height)
                    .clip_children()
                    .children(tiles)
                    .children(markers),
            )
            .child(
                Node::label()
                    .text(self.attribution())
                    .font_size(11.0)
                    .wrap(true),
            )
    }
}

pub struct Marker {
    pub coordinate: Coordinate,
    pub size: Size,
    pub node: Node,
}

/// Render raster tiles. HTTPS tile sources on native hosts require FFCrate's
/// `cache` feature, which enables the network image loader.
pub fn tile_nodes(viewport: Viewport, source: &Tiles) -> impl Iterator<Item = (Rect, Node)> + '_ {
    viewport.tiles().into_iter().map(move |placement| {
        let node = Node::picture()
            .src(source.url(placement.tile))
            .width(placement.frame.width)
            .height(placement.frame.height);
        (placement.frame, node)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tiles_wrap_at_the_dateline_and_never_request_invalid_rows() {
        let view = Viewport::new(
            Coordinate::new(0.0, 179.9).unwrap(),
            2.0,
            Size::new(480.0, 260.0),
        )
        .unwrap();
        assert!(view.tiles().iter().any(|entry| entry.tile.x == 0));
        assert!(view.tiles().iter().all(|entry| entry.tile.y < 4));
        let near = view.point(Coordinate::new(0.0, -179.9).unwrap());
        assert!((near.x - 240.0).abs() < 2.0);
    }

    #[test]
    fn zoom_preserves_the_coordinate_under_the_pointer() {
        let center = Coordinate::new(54.0, 40.0).unwrap();
        let marker = Coordinate::new(55.0, 44.0).unwrap();
        let view = Viewport::new(center, 4.0, Size::new(480.0, 320.0)).unwrap();
        let anchor = view.point(marker);
        let moved = view.zoom_at(6.5, anchor).point(marker);
        assert!((moved.x - anchor.x).abs() < 0.01);
        assert!((moved.y - anchor.y).abs() < 0.01);
    }
}
