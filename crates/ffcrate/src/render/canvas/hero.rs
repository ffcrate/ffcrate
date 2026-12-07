use alloc::{boxed::Box, collections::BTreeMap, rc::Rc};

use crate::{
    Canvas, Easing, GlobalId, ImageCrop, ImageFit, Node, NodeKind, Pose, Rect, Size,
    animation::HeroSpec,
};

use super::snapshot::Snapshot;

#[derive(Default)]
pub(super) struct State {
    frame: u64,
    items: BTreeMap<GlobalId, Record>,
}

#[derive(Clone, Copy)]
pub(super) struct Geometry {
    pub(super) bounds: Rect,
    pub(super) clip: Rect,
    pub(super) content: Rect,
    pub(super) radius: f32,
    pub(super) opacity: f32,
}

fn mix(a: f32, b: f32, amount: f32) -> f32 {
    a + (b - a) * amount
}

fn between(a: Rect, b: Rect, amount: f32) -> Rect {
    Rect::new(
        mix(a.x, b.x, amount),
        mix(a.y, b.y, amount),
        mix(a.width, b.width, amount).max(0.0),
        mix(a.height, b.height, amount).max(0.0),
    )
}

impl Geometry {
    fn between(self, other: Self, amount: f32) -> Self {
        Self {
            bounds: between(self.bounds, other.bounds, amount),
            clip: between(self.clip, other.clip, amount),
            content: between(self.content, other.content, amount),
            radius: mix(self.radius, other.radius, amount).max(0.0),
            opacity: mix(self.opacity, other.opacity, amount).clamp(0.0, 1.0),
        }
    }
}

fn fit_picture(box_: Rect, size: Size, fit: ImageFit) -> Rect {
    fit.bounds(box_, size)
}

fn pictures_match(from: &Node, to: &Node) -> bool {
    let picture = |node: &Node| {
        node.kind == NodeKind::Image
            && node.drawing.is_none()
            && node.vector.is_none()
            && node.children.is_empty()
    };
    picture(from) && picture(to) && !from.text.is_empty() && from.text == to.text
}

struct Record {
    seen: u64,
    destination: bool,
    geometry: Geometry,
    view: Rc<Node>,
    flight: Option<Box<Flight>>,
}

struct Flight {
    from: Geometry,
    source: Rc<Node>,
    view: FlightView,
    start: u64,
    duration: u32,
    easing: Easing,
}

enum FlightView {
    Picture {
        size: Size,
        from: Rect,
    },
    Snapshots {
        old: Snapshot,
        new: Option<Snapshot>,
    },
}

impl Flight {
    fn at(&self, now: u64) -> f32 {
        (now.saturating_sub(self.start) as f32 / self.duration as f32).min(1.0)
    }
}

impl State {
    pub(super) fn begin(&mut self) {
        self.frame = self.frame.wrapping_add(1);
    }

    pub(super) fn observe(
        &mut self,
        node: &Node,
        spec: HeroSpec,
        geometry: Geometry,
        now: u64,
        reduced: bool,
        rtl: bool,
        canvas: &mut dyn Canvas,
    ) -> bool {
        let id = GlobalId::new(spec.id);
        let record = self.items.entry(id).or_insert_with(|| Record {
            seen: self.frame,
            destination: spec.destination,
            geometry,
            view: Rc::new(node.clone()),
            flight: None,
        });
        let adjacent = record.seen.wrapping_add(1) == self.frame;
        let changed = record.destination != spec.destination;
        if changed {
            record.destination = spec.destination;
            let source = core::mem::replace(&mut record.view, Rc::new(node.clone()));
            let previous = record.flight.take();
            if adjacent
                && !reduced
                && spec.duration != 0
                && record.geometry.clip.visible()
                && geometry.clip.visible()
            {
                let mut from = record.geometry;
                let mut source = source;
                let mut picture = None;
                if let Some(flight) = previous {
                    let phase = flight.at(now);
                    let amount = flight.easing.sample(phase);
                    from = flight.from.between(record.geometry, amount);
                    if let FlightView::Picture { size, from } = flight.view {
                        let target = fit_picture(record.geometry.content, size, source.fit);
                        picture = Some((size, between(from, target, amount)));
                    } else if phase < 0.5 {
                        source = flight.source;
                    }
                }
                let shared = pictures_match(&source, node);
                let view = if shared
                    && let Some((size, from)) = picture.or_else(|| {
                        let size = canvas.image_size(&source.text)?;
                        (size.width > 0.0
                            && size.height > 0.0
                            && size.width.is_finite()
                            && size.height.is_finite())
                        .then(|| (size, fit_picture(from.content, size, source.fit)))
                    }) {
                    FlightView::Picture { size, from }
                } else {
                    let theme = node.style.theme.unwrap_or_default();
                    FlightView::Snapshots {
                        old: Snapshot::new((*source).clone(), theme, rtl, false),
                        new: (!shared).then(|| Snapshot::new(node.clone(), theme, rtl, false)),
                    }
                };
                record.flight = Some(Box::new(Flight {
                    from,
                    source,
                    view,
                    start: now,
                    duration: spec.duration,
                    easing: spec.easing,
                }));
            }
        } else if adjacent && record.view.as_ref() != node {
            if record.flight.as_ref().is_some_and(|flight| {
                matches!(flight.view, FlightView::Picture { .. })
                    && !pictures_match(&flight.source, node)
            }) {
                record.flight = None;
            }
            record.view = Rc::new(node.clone());
        }
        record.seen = self.frame;
        record.geometry = geometry;
        if record
            .flight
            .as_ref()
            .is_some_and(|flight| reduced || flight.at(now) >= 1.0)
        {
            record.flight = None;
        }
        record.flight.is_some()
    }

    pub(super) fn active(&self) -> bool {
        self.items.values().any(|record| record.flight.is_some())
    }

    pub(super) fn paint(&mut self, now: u64, canvas: &mut dyn Canvas) {
        self.items.retain(|_, record| record.seen == self.frame);
        for record in self.items.values_mut() {
            let Some(flight) = &mut record.flight else {
                continue;
            };
            let phase = flight.at(now);
            let amount = flight.easing.sample(phase);
            let frame = flight.from.between(record.geometry, amount);
            let clip = frame.bounds.intersection(frame.clip);
            if !clip.visible() {
                continue;
            }
            canvas.push_clip(clip);
            canvas.push_rounded_clip(frame.bounds, frame.radius);
            match &mut flight.view {
                FlightView::Picture { size, from } => {
                    let target = fit_picture(record.geometry.content, *size, record.view.fit);
                    canvas.push_clip(frame.content);
                    canvas.image_opacity(
                        between(*from, target, amount),
                        &flight.source.text,
                        ImageFit::Stretch,
                        ImageCrop::FULL,
                        frame.opacity,
                    );
                    canvas.pop_clip();
                }
                FlightView::Snapshots { old, new: None } => {
                    old.paint(frame.bounds, Pose::IDENTITY, canvas);
                }
                FlightView::Snapshots {
                    old,
                    new: Some(new),
                } => {
                    let alpha = ((phase - 0.15) / 0.7).clamp(0.0, 1.0);
                    if alpha < 1.0 {
                        old.paint(frame.bounds, Pose::IDENTITY.opacity(1.0 - alpha), canvas);
                    }
                    if alpha > 0.0 {
                        new.paint(frame.bounds, Pose::IDENTITY.opacity(alpha), canvas);
                    }
                }
            }
            canvas.pop_clip();
            canvas.pop_clip();
        }
    }
}
