use alloc::{format, string::String, vec::Vec};
use core::f64::consts::TAU;

pub type Point = (f64, f64);

pub struct Numbers<'a> {
    text: &'a str,
    cursor: usize,
}

impl<'a> Numbers<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { text, cursor: 0 }
    }
    fn skip(&mut self) {
        while self
            .text
            .as_bytes()
            .get(self.cursor)
            .is_some_and(|b| b.is_ascii_whitespace() || *b == b',')
        {
            self.cursor += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip();
        self.text.as_bytes().get(self.cursor).copied()
    }
    pub fn value(&mut self) -> Result<f64, String> {
        self.skip();
        let bytes = self.text.as_bytes();
        let start = self.cursor;
        if bytes
            .get(self.cursor)
            .is_some_and(|b| matches!(b, b'+' | b'-'))
        {
            self.cursor += 1;
        }
        while bytes.get(self.cursor).is_some_and(u8::is_ascii_digit) {
            self.cursor += 1;
        }
        if bytes.get(self.cursor) == Some(&b'.') {
            self.cursor += 1;
            while bytes.get(self.cursor).is_some_and(u8::is_ascii_digit) {
                self.cursor += 1;
            }
        }
        if bytes
            .get(self.cursor)
            .is_some_and(|b| matches!(b, b'e' | b'E'))
        {
            self.cursor += 1;
            if bytes
                .get(self.cursor)
                .is_some_and(|b| matches!(b, b'+' | b'-'))
            {
                self.cursor += 1;
            }
            while bytes.get(self.cursor).is_some_and(u8::is_ascii_digit) {
                self.cursor += 1;
            }
        }
        self.text[start..self.cursor]
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite() && n.abs() <= 1_000_000.0)
            .ok_or_else(|| format!("invalid SVG coordinate near byte {start}"))
    }
    fn flag(&mut self) -> Result<bool, String> {
        let on = match self.peek() {
            Some(b'0') => false,
            Some(b'1') => true,
            _ => return Err("SVG arc flag must be 0 or 1".into()),
        };
        self.cursor += 1;
        Ok(on)
    }
    pub fn all(mut self) -> Result<Vec<f64>, String> {
        let mut vals = Vec::new();
        while self.peek().is_some() {
            vals.push(self.value()?);
        }
        Ok(vals)
    }
    fn point(&mut self, base: Point) -> Result<Point, String> {
        Ok((self.value()? + base.0, self.value()? + base.1))
    }
}

#[derive(Clone)]
pub struct Path {
    pub points: Vec<Point>,
    pub closed: bool,
}

pub fn parse(data: &str) -> Result<Vec<Path>, String> {
    let mut out = Vec::new();
    let mut line = Vec::new();
    let mut nums = Numbers::new(data);
    let mut command = b'M';
    let mut cursor = (0.0, 0.0);
    let mut first = cursor;
    let mut cubic = None;
    let mut quadratic = None;
    let mut segments = 0usize;
    while let Some(byte) = nums.peek() {
        if byte.is_ascii_alphabetic() {
            command = byte;
            nums.cursor += 1;
        }
        let verb = command.to_ascii_uppercase();
        let base = if command.is_ascii_lowercase() {
            cursor
        } else {
            (0.0, 0.0)
        };
        let prev_cubic = cubic.take();
        let prev_quad = quadratic.take();
        if !matches!(verb, b'M' | b'Z') && line.is_empty() {
            line.push(cursor);
            first = cursor;
        }
        match verb {
            b'M' => {
                if !line.is_empty() {
                    out.push(Path {
                        points: std::mem::take(&mut line),
                        closed: false,
                    });
                }
                cursor = nums.point(base)?;
                first = cursor;
                line.push(cursor);
                command = if command == b'M' { b'L' } else { b'l' };
            }
            b'L' => {
                cursor = nums.point(base)?;
                line.push(cursor);
            }
            b'H' => {
                cursor.0 = base.0 + nums.value()?;
                line.push(cursor);
            }
            b'V' => {
                cursor.1 = base.1 + nums.value()?;
                line.push(cursor);
            }
            b'C' | b'S' => {
                let a = if verb == b'S' {
                    reflect(cursor, prev_cubic)
                } else {
                    nums.point(base)?
                };
                let b = nums.point(base)?;
                let end = nums.point(base)?;
                cubic = Some(b);
                curve(&mut line, [cursor, a, b, end]);
                cursor = end;
            }
            b'Q' | b'T' => {
                let q = if verb == b'T' {
                    reflect(cursor, prev_quad)
                } else {
                    nums.point(base)?
                };
                let end = nums.point(base)?;
                quadratic = Some(q);
                curve(
                    &mut line,
                    [
                        cursor,
                        lerp(cursor, q, 2.0 / 3.0),
                        lerp(end, q, 2.0 / 3.0),
                        end,
                    ],
                );
                cursor = end;
            }
            b'A' => {
                let rays = (nums.value()?.abs(), nums.value()?.abs());
                let rotation = nums.value()?.to_radians();
                let large = nums.flag()?;
                let forward = nums.flag()?;
                let end = nums.point(base)?;
                arc(&mut line, cursor, end, rays, rotation, large, forward);
                cursor = end;
            }
            b'Z' if byte.is_ascii_alphabetic() => {
                if !line.is_empty() {
                    out.push(Path {
                        points: std::mem::take(&mut line),
                        closed: true,
                    });
                }
                cursor = first;
            }
            _ => return Err(format!("unsupported SVG path command {}", command as char)),
        }
        segments += 1;
        if segments > 16_384 {
            return Err("SVG path has too many segments".into());
        }
    }
    if !line.is_empty() {
        out.push(Path {
            points: line,
            closed: false,
        });
    }
    Ok(out)
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}
fn reflect(a: Point, prev: Option<Point>) -> Point {
    prev.map_or(a, |p| (2.0 * a.0 - p.0, 2.0 * a.1 - p.1))
}

fn curve(out: &mut Vec<Point>, p: [Point; 4]) {
    for step in 1..=20 {
        let t = f64::from(step) / 20.0;
        let (a, b, c) = (
            lerp(p[0], p[1], t),
            lerp(p[1], p[2], t),
            lerp(p[2], p[3], t),
        );
        out.push(lerp(lerp(a, b, t), lerp(b, c, t), t));
    }
}

fn arc(
    out: &mut Vec<Point>,
    start: Point,
    end: Point,
    mut r: Point,
    angle: f64,
    large: bool,
    forward: bool,
) {
    if start == end {
        return;
    }
    if r.0 == 0.0 || r.1 == 0.0 {
        out.push(end);
        return;
    }
    let (s, c) = angle.sin_cos();
    let (x, y) = ((start.0 - end.0) / 2.0, (start.1 - end.1) / 2.0);
    let (u, v) = (c * x + s * y, -s * x + c * y);
    let fix = (u / r.0).hypot(v / r.1).max(1.0);
    r.0 *= fix;
    r.1 *= fix;
    let sum = (u / r.0).powi(2) + (v / r.1).powi(2);
    let factor = ((1.0 - sum).max(0.0) / sum).sqrt() * if large == forward { -1.0 } else { 1.0 };
    let (cx, cy) = (factor * r.0 * v / r.1, -factor * r.1 * u / r.0);
    let a = ((v - cy) / r.1).atan2((u - cx) / r.0);
    let b = ((-v - cy) / r.1).atan2((-u - cx) / r.0);
    let delta = if forward {
        (b - a).rem_euclid(TAU)
    } else {
        -((a - b).rem_euclid(TAU))
    };
    let center = (
        c * cx - s * cy + (start.0 + end.0) / 2.0,
        s * cx + c * cy + (start.1 + end.1) / 2.0,
    );
    let count = ((delta.abs() / TAU * 72.0).ceil() as usize).max(1);
    for step in 1..count {
        let (dy, dx) = (a + delta * step as f64 / count as f64).sin_cos();
        out.push((
            center.0 + c * r.0 * dx - s * r.1 * dy,
            center.1 + s * r.0 * dx + c * r.1 * dy,
        ));
    }
    out.push(end);
}
