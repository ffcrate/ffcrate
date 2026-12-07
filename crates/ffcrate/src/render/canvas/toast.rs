use alloc::{collections::BTreeMap, string::ToString, vec::Vec};

use crate::{Action, ActionKind, Canvas, Color, Point, Rect, widgets::toast::ToastTimer};

use super::Hit;

struct Clock {
    spec: ToastTimer,
    remaining: u64,
    seen: bool,
    visible: bool,
    bounds: Rect,
    focusable: Vec<u64>,
    fired: bool,
}

#[derive(Default)]
pub(super) struct Timers {
    clocks: BTreeMap<u64, Clock>,
    last: Option<u64>,
    blurred: bool,
    exit_progress: Option<f32>,
}

impl Timers {
    pub(super) fn exit_snapshot(progress: Option<f32>) -> Self {
        Self {
            exit_progress: progress,
            ..Self::default()
        }
    }

    pub(super) fn progress(&self, key: u64, spec: ToastTimer) -> f32 {
        if let Some(progress) = self.exit_progress {
            return progress;
        }
        let Some(duration) = spec.milliseconds else {
            return 1.0;
        };
        self.clocks
            .get(&key)
            .filter(|clock| clock.spec == spec)
            .map_or(0.0, |clock| {
                u64::from(duration).saturating_sub(clock.remaining) as f32 / duration.max(1) as f32
            })
    }

    pub(super) fn begin(&mut self) {
        for clock in self.clocks.values_mut() {
            clock.seen = false;
            clock.visible = false;
        }
    }

    pub(super) fn park(&mut self, waiting: &[(u64, u64)]) {
        for &(key, revision) in waiting {
            if let Some(clock) = self
                .clocks
                .get_mut(&key)
                .filter(|clock| clock.spec.revision == revision)
            {
                clock.seen = true;
                clock.fired = false;
            }
        }
    }

    pub(super) fn end(&mut self) {
        self.clocks.retain(|_, clock| clock.seen);
        if self.clocks.is_empty() {
            self.last = None;
        }
    }

    pub(super) fn paint(&mut self, key: u64, spec: ToastTimer, bounds: Rect, hits: &[Hit]) {
        let Some(milliseconds) = spec.milliseconds else {
            return;
        };
        let initial = || Clock {
            spec,
            remaining: u64::from(milliseconds),
            seen: false,
            visible: false,
            bounds,
            focusable: Vec::new(),
            fired: false,
        };
        let clock = self.clocks.entry(key).or_insert_with(initial);
        if spec != clock.spec {
            *clock = initial();
        }
        clock.seen = true;
        clock.visible = true;
        clock.bounds = bounds;
        clock.focusable.clear();
        clock
            .focusable
            .extend(hits.iter().filter(|hit| hit.focusable).map(|hit| hit.key));
    }

    pub(super) fn focus(&mut self, active: bool) {
        self.blurred = !active;
        self.last = None;
    }

    pub(super) fn tick(
        &mut self,
        now: u64,
        pointer: Option<Point>,
        focus: Option<u64>,
        modal: bool,
        actions: &mut Vec<Action>,
    ) -> bool {
        if self.clocks.is_empty() {
            return false;
        }
        let elapsed = self
            .last
            .replace(now)
            .map_or(0, |last| now.saturating_sub(last));
        if elapsed == 0 || self.blurred || modal {
            return false;
        }
        let mut changed = false;
        for (&key, clock) in &mut self.clocks {
            if !clock.visible
                || clock.fired
                || pointer.is_some_and(|point| clock.bounds.contains(point))
                || focus.is_some_and(|key| clock.focusable.contains(&key))
            {
                continue;
            }
            changed = true;
            clock.remaining = clock.remaining.saturating_sub(elapsed);
            if clock.remaining == 0 {
                clock.fired = true;
                let mut action = Action::new(key, clock.spec.callback, ActionKind::ToastTimeout);
                action.value = clock.spec.revision.to_string();
                actions.push(action);
            }
        }
        changed
    }
}

pub(super) fn paint_edge(
    canvas: &mut dyn Canvas,
    area: Rect,
    clip: Rect,
    radius: f32,
    color: Color,
    progress: f32,
) {
    if progress == 0.0 {
        return;
    }
    canvas.push_clip(clip);
    canvas.push_rounded_clip(area, radius);
    canvas.fill(
        Rect::new(
            area.x,
            area.y,
            area.width * progress,
            2.0_f32.min(area.height),
        ),
        color,
        0.0,
    );
    canvas.pop_clip();
    canvas.pop_clip();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_and_blur_pause_visible_time_and_revisions_restart_the_clock() {
        let mut timers = Timers::default();
        let spec = ToastTimer {
            callback: 1,
            revision: 2,
            milliseconds: Some(1_000),
            tint: crate::ColorRole::Accent,
        };
        let bounds = Rect::new(0.0, 0.0, 40.0, 40.0);
        timers.paint(42, spec, bounds, &[]);
        let mut actions = Vec::new();
        assert_eq!(timers.progress(42, spec), 0.0);
        assert_eq!(
            timers.progress(
                42,
                ToastTimer {
                    milliseconds: None,
                    ..spec
                }
            ),
            1.0
        );
        assert!(!timers.tick(0, None, None, false, &mut actions));
        assert!(timers.tick(500, None, None, false, &mut actions));
        assert!(!timers.tick(5_000, Some(Point::new(3.0, 3.0)), None, false, &mut actions));
        assert_eq!(timers.progress(42, spec), 0.5);
        timers.begin();
        timers.park(&[(42, spec.revision)]);
        timers.end();
        assert!(!timers.tick(8_000, None, None, false, &mut actions));
        timers.begin();
        timers.paint(42, spec, bounds, &[]);
        timers.end();
        assert_eq!(timers.progress(42, spec), 0.5);
        timers.focus(false);
        timers.tick(10_000, None, None, false, &mut actions);
        timers.focus(true);
        timers.tick(20_000, None, None, false, &mut actions);
        timers.tick(20_499, None, None, false, &mut actions);
        assert!(actions.is_empty());
        timers.tick(20_500, None, None, false, &mut actions);
        timers.tick(30_000, None, None, false, &mut actions);
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].value, "2");
        assert_eq!(timers.progress(42, spec), 1.0);
        assert_eq!(Timers::exit_snapshot(Some(0.65)).progress(42, spec), 0.65);
        timers.begin();
        timers.paint(
            42,
            ToastTimer {
                revision: 3,
                ..spec
            },
            bounds,
            &[],
        );
        timers.end();
        timers.tick(30_999, None, None, false, &mut actions);
        assert_eq!(actions.len(), 1);
        timers.tick(31_000, None, None, false, &mut actions);
        assert_eq!(actions[1].value, "3");
    }
}
