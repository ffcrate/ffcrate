use std::{
    any::Any,
    cell::RefCell,
    ffi::c_void,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use crate::devtools::diagnostics::{CLOSE, Kind, Log, Mode, Report, UI_HANG_MS};
use crate::{
    Action, ActionKind, Canvas, Color, Event, Key, Node, Point, PointerPhase, Rect, Size, Ui,
    UiResponse,
};

pub(super) struct Watchdog {
    beat: Arc<AtomicU64>,
}

impl Watchdog {
    pub(super) fn new(epoch: Instant) -> Self {
        let beat = Arc::new(AtomicU64::new(0));
        let sample = Arc::downgrade(&beat);
        let _ = thread::Builder::new()
            .name("FFCrate UI watchdog".into())
            .spawn(move || {
                let mut noticed = 0;
                loop {
                    thread::sleep(Duration::from_millis(75));
                    let Some(beat) = sample.upgrade() else { break };
                    let last = beat.load(Ordering::Acquire);
                    let elapsed = (epoch.elapsed().as_millis() as u64 + 1).saturating_sub(last);
                    if last != 0 && last != noticed && elapsed >= UI_HANG_MS as u64 {
                        noticed = last;
                        eprintln!("FFCrate DevTools: no UI callback for at least {elapsed} ms");
                    }
                }
            });
        Self { beat }
    }

    pub(super) fn beat(&self, millis: u64) {
        self.beat.store(millis.saturating_add(1), Ordering::Release);
    }

    pub(super) fn pause(&self) {
        self.beat.store(0, Ordering::Release);
    }
}

#[derive(Default)]
pub(super) struct Surface {
    root: Option<Node>,
    revision: Option<u64>,
    bounds: Rect,
    mode: Mode,
    pointer: Option<u32>,
    ui: Ui,
}

impl Surface {
    pub(super) fn update(&mut self, log: Option<&Log>) -> bool {
        let revision = log.map(Log::revision);
        if revision == self.revision {
            return false;
        }
        self.revision = revision;
        let mode = log.map_or(Mode::Hidden, Log::mode);
        if mode != self.mode {
            self.pointer = None;
            self.ui.event(Event::Blur);
        }
        let root = log.and_then(Log::panel);
        if self.root == root && mode == self.mode {
            return false;
        }
        self.root = root;
        self.mode = mode;
        self.ui.invalidate_layout();
        true
    }

    pub(super) fn paint(
        &mut self,
        size: Size,
        viewport: Rect,
        keyboard_visible: bool,
        canvas: &mut dyn Canvas,
    ) -> bool {
        let Some(root) = self.root.as_ref() else {
            return false;
        };
        let details = self.mode == Mode::Details;
        let width = (viewport.width - 24.0).clamp(0.0, if details { 600.0 } else { 406.0 });
        let height = (viewport.height - 24.0).clamp(0.0, if details { 442.0 } else { 62.0 });
        let x = viewport.x + (viewport.width - width) / 2.0;
        let y = viewport.y
            + if details {
                (viewport.height - height) / 2.0
            } else if keyboard_visible {
                8.0_f32.min((viewport.height - height).max(0.0))
            } else {
                (viewport.height - height - 14.0).max(0.0)
            };
        self.bounds = Rect::new(x, y, width, height);
        if details {
            canvas.fill(
                Rect::new(0.0, 0.0, size.width, size.height),
                Color::rgba(10, 13, 20, 154),
                0.0,
            );
        }
        self.ui.paint_overlay(root, size, self.bounds, canvas);
        true
    }

    pub(super) fn intercepts(&self, at: Point) -> bool {
        self.root.is_some() && (self.mode == Mode::Details || self.bounds.contains(at))
    }

    #[cfg(feature = "agent")]
    pub(super) fn accessibility_tree(&self) -> &[crate::AccessibleNode] {
        if self.root.is_some() {
            self.ui.accessibility_tree()
        } else {
            &[]
        }
    }

    #[cfg(feature = "agent")]
    pub(super) fn accessibility_action(
        &mut self,
        id: u64,
        action: crate::AccessibilityAction,
    ) -> Option<UiResponse> {
        self.root.as_ref()?;
        self.ui.accessibility_action(id, action)
    }

    pub(super) fn tick(&mut self, now: u64) -> Option<UiResponse> {
        (self.mode == Mode::Details).then(|| self.ui.event(Event::Tick(now)))
    }

    pub(super) fn event(&mut self, event: &Event) -> Option<UiResponse> {
        self.root.as_ref()?;
        let modal = self.mode == Mode::Details;
        match event {
            Event::Blur => {
                self.pointer = None;
                self.ui.event(Event::Blur);
                None
            }
            Event::Key {
                key: Key::Escape, ..
            } if modal => Some(UiResponse {
                actions: vec![Action::new(CLOSE, CLOSE, ActionKind::Press)],
                ..Default::default()
            }),
            Event::Key { .. } if modal => Some(self.ui.event(event.clone())),
            Event::Pointer(pointer) => {
                if pointer.phase == PointerPhase::Down && self.bounds.contains(pointer.position) {
                    self.pointer = Some(pointer.id);
                }
                if self.pointer != Some(pointer.id) {
                    return modal.then(UiResponse::default);
                }
                if matches!(pointer.phase, PointerPhase::Up | PointerPhase::Cancel) {
                    self.pointer = None;
                }
                Some(self.ui.event(event.clone()))
            }
            Event::Wheel { position, .. } | Event::ContextMenu(position) if modal => {
                Some(if self.bounds.contains(*position) {
                    self.ui.event(event.clone())
                } else {
                    UiResponse::default()
                })
            }
            _ => None,
        }
    }
}

pub(super) unsafe fn panicked(
    context: *mut c_void,
    window: u64,
    phase: &str,
    error: &(dyn Any + Send),
) {
    let detail = error
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| error.downcast_ref::<&str>().copied())
        .unwrap_or("Unknown panic payload");
    let Some(host) = (unsafe { context.cast::<RefCell<super::Session>>().as_ref() }) else {
        return;
    };
    if let Ok(mut session) = host.try_borrow_mut()
        && let Some(profile) = &mut session.profile
    {
        let report = Report {
            error: true,
            message: format!("{phase}: {detail}"),
            source: None,
        };
        profile
            .inspector
            .report_issue(window, profile.now(), Kind::RuntimeException, "UI", report);
    }
}
