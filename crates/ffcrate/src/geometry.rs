#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    pub(crate) fn distance(self, other: Self) -> f32 {
        let x = self.x - other.x;
        let y = self.y - other.y;
        let squared = x * x + y * y;
        if squared == 0.0 || !squared.is_finite() {
            return squared;
        }
        let mut root = f32::from_bits((squared.to_bits() >> 1) + 0x1fc0_0000);
        for _ in 0..4 {
            root = 0.5 * (root + squared / root);
        }
        root
    }

    pub(crate) fn delta(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// A two-dimensional affine transform in logical pixels.
/// Coordinates map to `(a*x + c*y + tx, b*x + d*y + ty)`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Affine {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Affine {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    pub(crate) fn pose(pose: crate::Pose, rect: Rect) -> Self {
        let [a, b, c, d] = pose.basis();
        let x = rect.x + rect.width * pose.origin.x;
        let y = rect.y + rect.height * pose.origin.y;
        Self {
            a,
            b,
            c,
            d,
            tx: x - a * x - c * y + pose.translation.x + pose.relative.x * rect.width,
            ty: y - b * x - d * y + pose.translation.y + pose.relative.y * rect.height,
        }
    }

    pub(crate) fn between(from: Rect, to: Rect) -> Self {
        let a = if from.width == 0.0 {
            1.0
        } else {
            to.width / from.width
        };
        let d = if from.height == 0.0 {
            1.0
        } else {
            to.height / from.height
        };
        Self {
            a,
            d,
            tx: to.x - a * from.x,
            ty: to.y - d * from.y,
            ..Self::IDENTITY
        }
    }

    pub(crate) fn then(self, after: Self) -> Self {
        Self {
            a: after.a * self.a + after.c * self.b,
            b: after.b * self.a + after.d * self.b,
            c: after.a * self.c + after.c * self.d,
            d: after.b * self.c + after.d * self.d,
            tx: after.a * self.tx + after.c * self.ty + after.tx,
            ty: after.b * self.tx + after.d * self.ty + after.ty,
        }
    }

    pub fn point(self, point: Point) -> Point {
        Point::new(
            self.a * point.x + self.c * point.y + self.tx,
            self.b * point.x + self.d * point.y + self.ty,
        )
    }

    pub(crate) fn inverse(self) -> Option<Self> {
        let determinant = self.a * self.d - self.b * self.c;
        if determinant.abs() < 0.000001 {
            return None;
        }
        let a = self.d / determinant;
        let b = -self.b / determinant;
        let c = -self.c / determinant;
        let d = self.a / determinant;
        Some(Self {
            a,
            b,
            c,
            d,
            tx: -(a * self.tx + c * self.ty),
            ty: -(b * self.tx + d * self.ty),
        })
    }

    pub fn bounds(self, rect: Rect) -> Rect {
        let corners = [
            self.point(Point::new(rect.x, rect.y)),
            self.point(Point::new(rect.x + rect.width, rect.y)),
            self.point(Point::new(rect.x, rect.y + rect.height)),
            self.point(Point::new(rect.x + rect.width, rect.y + rect.height)),
        ];
        let left = corners.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
        let top = corners.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let right = corners
            .iter()
            .map(|p| p.x)
            .fold(f32::NEG_INFINITY, f32::max);
        let bottom = corners
            .iter()
            .map(|p| p.y)
            .fold(f32::NEG_INFINITY, f32::max);
        Rect::new(left, top, right - left, bottom - top)
    }
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn contains(self, point: Point) -> bool {
        point.x >= self.x
            && point.x < self.x + self.width
            && point.y >= self.y
            && point.y < self.y + self.height
    }

    pub fn inset(self, edges: Edges) -> Self {
        Self::new(
            self.x + edges.left,
            self.y + edges.top,
            (self.width - edges.x()).max(0.0),
            (self.height - edges.y()).max(0.0),
        )
    }

    pub fn intersection(self, other: Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        Self::new(
            x,
            y,
            ((self.x + self.width).min(other.x + other.width) - x).max(0.0),
            ((self.y + self.height).min(other.y + other.height) - y).max(0.0),
        )
    }

    pub(crate) fn visible(self) -> bool {
        self.width > 0.0 && self.height > 0.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Edges {
    pub const fn all(v: f32) -> Self {
        Self::axes(v, v)
    }
    pub const fn axes(x: f32, y: f32) -> Self {
        Self {
            top: y,
            right: x,
            bottom: y,
            left: x,
        }
    }
    pub(crate) fn x(self) -> f32 {
        self.left + self.right
    }
    pub(crate) fn y(self) -> f32 {
        self.top + self.bottom
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    pub const BLACK: Self = Self::rgb(0, 0, 0);

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }

    pub const fn hex(rgb: u32) -> Self {
        Self::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    pub const fn mix(self, other: Self, amount: f32) -> Self {
        const fn blend(a: u8, b: u8, amount: f32) -> u8 {
            (a as f32 + amount * (b as f32 - a as f32) + 0.5) as u8
        }
        let amount = amount.clamp(0.0, 1.0);
        Self::rgba(
            blend(self.r, other.r, amount),
            blend(self.g, other.g, amount),
            blend(self.b, other.b, amount),
            blend(self.a, other.a, amount),
        )
    }
}
