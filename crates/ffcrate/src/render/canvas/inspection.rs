use super::*;

#[derive(Default)]
pub(super) struct Regions {
    enabled: bool,
    painted: Vec<Region>,
}

struct Region {
    key: Option<u64>,
    visible: Rect,
    frame: Rect,
}

impl Regions {
    pub(super) fn begin(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.painted.clear();
    }

    pub(super) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(super) fn record(&mut self, key: Option<u64>, visible: Rect, frame: Rect) {
        if self.enabled {
            self.painted.push(Region {
                key,
                visible,
                frame,
            });
        }
    }
}

impl Ui {
    pub(crate) fn reveal_inspected_row(&mut self, scroll: u64, top: f32, height: f32) {
        let viewport = self
            .hits
            .iter()
            .find(|hit| hit.key == scroll)
            .map(|hit| hit.area.height);
        let position = self.scroll.entry(scroll).or_default();
        let offset = match viewport {
            Some(size) if top >= position.offset && top + height <= position.offset + size => {
                return;
            }
            Some(size) => (top - size / 2.0).max(0.0),
            None => top,
        };
        position.stop();
        position.offset = offset;
    }

    pub(crate) fn inspected_keys_at(&self, point: Point) -> impl Iterator<Item = u64> + '_ {
        self.inspection_regions
            .painted
            .iter()
            .rev()
            .filter(move |region| region.visible.contains(point))
            .map_while(|region| region.key)
    }

    pub(crate) fn inspected_frame(&self, key: u64) -> Option<Rect> {
        self.inspection_regions
            .painted
            .iter()
            .rev()
            .find(|region| region.key == Some(key))
            .map(|region| region.frame)
    }

    pub(crate) fn paint_touch_targets(&self, theme: crate::Theme, canvas: &mut dyn Canvas) {
        let outline = ColorRole::InspectOutline.resolve(theme).with_alpha(175);
        let start = self.layers.focus_floor();
        for (index, hit) in self.hits.iter().enumerate().skip(start) {
            if hit.action == 0
                && hit.pointer_action == 0
                && hit.gestures == Gesture::NONE
                && !hit.focusable
                && hit.gesture_bindings.is_empty()
            {
                continue;
            }
            let bounds = hit.area.intersection(hit.clip);
            if bounds.visible()
                && self.layers.hit_floor(Point::new(
                    bounds.x + bounds.width / 2.0,
                    bounds.y + bounds.height / 2.0,
                )) <= index
            {
                paint_outline(bounds, outline, 0.0, canvas);
            }
        }
    }
}
