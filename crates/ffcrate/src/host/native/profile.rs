use std::time::{Duration, Instant};
use std::{io::Write, path::PathBuf};

use crate::devtools::{
    EXPAND_PERFORMANCE, FrameCounter, Inspector, PERFORMANCE_DETAIL_HEIGHT,
    PERFORMANCE_DETAIL_WIDTH, PERFORMANCE_HEIGHT, PERFORMANCE_WIDTH, ThreadMonitor, TracePhase,
};
use crate::{
    Action, ActionKind, Canvas, Event, Node, Point, PointerPhase, Rect, Size, Ui, UiResponse,
};

pub(super) const ROUTE: &str = "ffcrate:devtools";
const EVENT_LOOP: &str = "UI · event loop";

pub(super) fn save_trace(report: &str) -> std::io::Result<PathBuf> {
    #[cfg(target_os = "android")]
    let temporary = super::native::cache_dir();
    #[cfg(not(target_os = "android"))]
    let temporary = std::env::temp_dir();
    let directory = temporary.join("ffcrate-traces");
    std::fs::create_dir_all(&directory)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let path = directory.join(format!("ffcrate-{}-{stamp}.json", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    if let Err(error) = file.write_all(report.as_bytes()) {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

pub(super) struct Profile {
    pub(super) inspector: Inspector,
    pub(super) threads: ThreadMonitor,
    pub(super) window: Option<u64>,
    pub(super) inline: Option<u64>,
    pub(super) diagnostic_window: Option<u64>,
    watchdog: super::diagnostics::Watchdog,
    ui: FrameCounter,
    display_link: bool,
    epoch: Instant,
    sampled: Instant,
}

impl Profile {
    pub(super) fn new(threads: ThreadMonitor) -> Self {
        let now = Instant::now();
        Self {
            inspector: Inspector::default(),
            threads,
            window: None,
            inline: None,
            diagnostic_window: None,
            watchdog: super::diagnostics::Watchdog::new(now),
            ui: FrameCounter::new(0),
            display_link: false,
            epoch: now,
            sampled: now,
        }
    }

    pub(super) fn ui_tick(&mut self, display_link: bool) {
        if display_link && !self.display_link {
            self.display_link = true;
            self.inspector.remove_lane(EVENT_LOOP);
        }
        if self.display_link && !display_link {
            return;
        }
        let now = self.now();
        self.watchdog.beat(now as u64);
        self.ui.tick(now as u64);
        self.inspector.observe_ui_callback(now);
    }

    pub(super) fn now(&self) -> f64 {
        self.epoch.elapsed().as_secs_f64() * 1000.0
    }

    pub(super) fn timing(&mut self, phase: TracePhase, window: u64, start: Instant) {
        self.inspector.observe_duration(
            phase,
            window,
            start.saturating_duration_since(self.epoch).as_secs_f64() * 1000.0,
            start.elapsed().as_secs_f64() * 1000.0,
        );
    }

    pub(super) fn reset_callbacks(&mut self) {
        self.watchdog.pause();
        self.inspector.reset_ui_callbacks();
    }

    pub(super) fn sample(&mut self) -> bool {
        let now = Instant::now();
        if now.duration_since(self.sampled) < Duration::from_millis(250) {
            return false;
        }
        self.sampled = now;
        let rates = self.window.is_some()
            || self.inline.is_some()
            || self.inspector.performance_visible()
            || self.inspector.recording_performance()
            || self.inspector.picking_element();
        self.threads.publish(&mut self.inspector, rates);
        if !rates {
            return false;
        }
        let ui = if self.display_link {
            "UI · display link"
        } else {
            EVENT_LOOP
        };
        self.inspector.thread_rate(
            ui,
            &self.ui,
            now.duration_since(self.epoch).as_millis() as u64,
            false,
        );
        self.inspector
            .memory(super::native::resident_bytes(), "Process RAM");
        self.inspector.sample_counters(self.now());
        true
    }
}

#[derive(Default)]
pub(super) struct Overlay {
    root: Option<Node>,
    ui: Ui,
    bounds: Rect,
    origin: Option<Point>,
    capture: Option<(u32, Option<HeaderDrag>)>,
    expanded: bool,
}

struct HeaderDrag {
    down: Point,
    grab: Point,
    moved: bool,
}

impl Overlay {
    pub(super) fn new() -> Self {
        let mut overlay = Self::default();
        #[cfg(target_os = "ios")]
        overlay.ui.set_scroll_physics(crate::ScrollPhysics::Ios);
        #[cfg(target_os = "android")]
        overlay.ui.set_scroll_physics(crate::ScrollPhysics::Android);
        overlay
            .ui
            .set_reduced_motion(super::native::reduced_motion());
        overlay
    }

    pub(super) fn update(&mut self, root: Option<Node>, expanded: bool) -> bool {
        if root == self.root && self.expanded == expanded {
            return false;
        }
        if root.is_none() {
            self.cancel();
        }
        self.root = root;
        self.expanded = expanded;
        self.ui.invalidate_layout();
        true
    }

    pub(super) fn contains(&self, at: Point) -> bool {
        self.root.is_some() && self.bounds.contains(at)
    }

    pub(super) fn paint(&mut self, size: Size, viewport: Rect, canvas: &mut dyn Canvas) -> bool {
        let Some(root) = &self.root else { return false };
        let (width, height) = if self.expanded {
            (PERFORMANCE_DETAIL_WIDTH, PERFORMANCE_DETAIL_HEIGHT)
        } else {
            (PERFORMANCE_WIDTH, PERFORMANCE_HEIGHT)
        };
        let width = (viewport.width - 16.0).clamp(0.0, width);
        let height = (viewport.height - 16.0).clamp(0.0, height);
        let right = viewport.x + viewport.width - width;
        let bottom = viewport.y + viewport.height - height;
        let origin = self
            .origin
            .unwrap_or(Point::new(right - 8.0, bottom - 64.0));
        self.bounds = Rect::new(
            origin.x.clamp(viewport.x, right),
            origin.y.clamp(viewport.y, bottom),
            width,
            height,
        );
        self.ui.paint_overlay(root, size, self.bounds, canvas);
        true
    }

    pub(super) fn tick(&mut self, now: u64) -> Option<UiResponse> {
        (self.expanded && self.root.is_some()).then(|| self.ui.event(Event::Tick(now)))
    }

    pub(super) fn event(&mut self, event: &Event) -> Option<UiResponse> {
        let mut response = UiResponse::default();
        match event {
            Event::Blur => {
                self.cancel();
                return None;
            }
            Event::Wheel { position, .. } | Event::ContextMenu(position)
                if self.contains(*position) =>
            {
                return Some(if self.expanded {
                    self.ui.event(event.clone())
                } else {
                    response
                });
            }
            Event::Pointer(pointer) => {
                if self.capture.is_none()
                    && pointer.phase == PointerPhase::Down
                    && self.contains(pointer.position)
                {
                    let header = pointer.position.y < self.bounds.y + PERFORMANCE_HEIGHT;
                    let down = pointer.position;
                    self.capture = Some((
                        pointer.id,
                        header.then(|| HeaderDrag {
                            down,
                            grab: down.delta(Point::new(self.bounds.x, self.bounds.y)),
                            moved: false,
                        }),
                    ));
                }
                let Some((id, drag)) = &mut self.capture else {
                    return None;
                };
                if *id != pointer.id {
                    return None;
                }
                if let Some(drag) = drag {
                    if pointer.phase == PointerPhase::Move {
                        drag.moved |= drag.down.distance(pointer.position) > 6.0;
                        if drag.moved {
                            self.origin = Some(pointer.position.delta(drag.grab));
                            response.redraw = true;
                        }
                    }
                    if pointer.phase == PointerPhase::Up
                        && !drag.moved
                        && drag.down.distance(pointer.position) <= 6.0
                    {
                        response.actions.push(Action::new(
                            EXPAND_PERFORMANCE,
                            EXPAND_PERFORMANCE,
                            ActionKind::Press,
                        ));
                    }
                } else {
                    response = self.ui.event(Event::Pointer(*pointer));
                }
                if matches!(pointer.phase, PointerPhase::Up | PointerPhase::Cancel) {
                    self.capture = None;
                }
            }
            _ => return None,
        }
        Some(response)
    }

    fn cancel(&mut self) {
        self.capture = None;
        self.ui.event(Event::Blur);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PointerEvent;

    #[test]
    fn a_tap_opens_details_and_a_drag_moves_the_overlay_without_opening_it() {
        let mut overlay = Overlay {
            root: Some(Node::view()),
            bounds: Rect::new(20.0, 20.0, PERFORMANCE_WIDTH, PERFORMANCE_HEIGHT),
            ..Overlay::default()
        };
        let pointer =
            |phase, x| Event::Pointer(PointerEvent::new(1, phase, Point::new(x, 30.0), 0));
        assert!(overlay.event(&pointer(PointerPhase::Move, 50.0)).is_none());

        overlay.event(&pointer(PointerPhase::Down, 50.0));
        let tap = overlay.event(&pointer(PointerPhase::Up, 53.0)).unwrap();
        assert_eq!(tap.actions[0].id, EXPAND_PERFORMANCE);

        overlay.event(&pointer(PointerPhase::Down, 50.0));
        assert!(
            overlay
                .event(&pointer(PointerPhase::Move, 85.0))
                .unwrap()
                .redraw
        );
        let release = overlay.event(&pointer(PointerPhase::Up, 85.0)).unwrap();
        assert!(release.actions.is_empty());
        assert_eq!(overlay.origin, Some(Point::new(55.0, 20.0)));
    }
}
