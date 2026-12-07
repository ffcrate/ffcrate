use crate::{
    Canvas, ColorRole, Event, Key, Node, Point, PointerPhase, Rect, Size, Ui, UiResponse,
    devtools::{DeveloperMode, Inspector},
};

#[derive(Default)]
pub(super) struct Layer {
    root: Option<Node>,
    mode: DeveloperMode,
    inline: bool,
    at_top: bool,
    bounds: Rect,
    ui: Ui,
    press: Option<(u32, Point, bool)>,
}

pub(super) enum Input {
    Handled(UiResponse),
    Pick(Point),
    Preview(Option<Point>),
    Dismiss,
}

impl Layer {
    pub(super) fn update(
        &mut self,
        root: Option<Node>,
        mode: DeveloperMode,
        at_top: bool,
        inline: bool,
    ) -> bool {
        if self.root == root && self.mode == mode && self.at_top == at_top && self.inline == inline
        {
            return false;
        }
        if self.mode != mode || self.inline != inline {
            self.press = None;
            self.ui.event(Event::Blur);
        }
        self.root = root;
        self.mode = mode;
        self.at_top = at_top;
        self.inline = inline;
        self.ui.invalidate_layout();
        true
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(super) fn intercepts(&self) -> bool {
        self.root.is_some()
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(super) fn pick_cursor(&self, position: Point) -> bool {
        self.mode.is_picking() && !self.bounds.contains(position)
    }

    pub(super) fn reveal_selected(&mut self, inspector: &Inspector) {
        inspector.reveal_selected(&mut self.ui);
    }

    pub(super) fn modal_ui(&self) -> bool {
        self.inline || self.mode == DeveloperMode::Menu
    }

    pub(super) fn ui(&self) -> &Ui {
        &self.ui
    }

    pub(super) fn ui_mut(&mut self) -> &mut Ui {
        &mut self.ui
    }

    pub(super) fn paint(&mut self, size: Size, viewport: Rect, canvas: &mut dyn Canvas) -> bool {
        let Some(root) = &self.root else { return false };
        let menu = self.mode == DeveloperMode::Menu;
        self.bounds = if self.inline {
            viewport
        } else {
            let max_height = match self.mode {
                DeveloperMode::Menu => 310.0,
                DeveloperMode::Selecting => 54.0,
                _ => 264.0,
            };
            let width = (viewport.width - 16.0).clamp(0.0, 412.0);
            let height = (viewport.height - 16.0).clamp(0.0, max_height);
            let x = viewport.x + (viewport.width - width) / 2.0;
            let y = if !menu && self.at_top {
                viewport.y + 8.0
            } else {
                viewport.y + viewport.height - height - 8.0
            };
            Rect::new(x, y, width, height)
        };
        if menu {
            canvas.fill(
                Rect::new(0.0, 0.0, size.width, size.height),
                ColorRole::Shadow
                    .resolve(root.style.theme.unwrap_or_default())
                    .with_alpha(110),
                0.0,
            );
        }
        self.ui.paint_overlay(root, size, self.bounds, canvas);
        true
    }

    pub(super) fn tick(&mut self, now: u64) -> Option<UiResponse> {
        self.root.as_ref()?;
        Some(self.ui.event(Event::Tick(now)))
    }

    pub(super) fn event(&mut self, event: &Event) -> Option<Input> {
        self.root.as_ref()?;
        let mut response = UiResponse::default();
        match event {
            Event::Key {
                key: Key::Escape, ..
            } => return Some(Input::Dismiss),
            Event::Key { .. } => response = self.ui.event(event.clone()),
            Event::Blur => {
                self.press = None;
                if self.mode.is_picking() {
                    return Some(Input::Preview(None));
                }
                response = self.ui.event(Event::Blur);
            }
            Event::Wheel { position, .. } if self.bounds.contains(*position) => {
                response = self.ui.event(event.clone());
            }
            Event::Wheel { .. } if self.mode.is_picking() => return None,
            Event::Pointer(pointer) => {
                if pointer.phase == PointerPhase::Down && self.press.is_none() {
                    let inside = self.bounds.contains(pointer.position);
                    self.press = Some((pointer.id, pointer.position, inside));
                }
                if let Some((id, down, inside)) = self.press
                    && id == pointer.id
                {
                    if matches!(pointer.phase, PointerPhase::Up | PointerPhase::Cancel) {
                        self.press = None;
                    }
                    if inside {
                        response = self.ui.event(event.clone());
                    } else if pointer.phase == PointerPhase::Up
                        && !self.bounds.contains(pointer.position)
                        && down.distance(pointer.position) <= 9.0
                    {
                        return Some(if self.mode.is_picking() {
                            Input::Pick(pointer.position)
                        } else {
                            Input::Dismiss
                        });
                    }
                } else if pointer.phase == PointerPhase::Move {
                    let inside = self.bounds.contains(pointer.position);
                    if inside {
                        response = self.ui.event(event.clone());
                    }
                    if self.mode.is_picking() && !response.redraw {
                        return Some(Input::Preview((!inside).then_some(pointer.position)));
                    }
                }
            }
            _ => {}
        }
        Some(Input::Handled(response))
    }
}
