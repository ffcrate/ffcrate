//! Drive a scene with real Canvas input handling and a deterministic clock.
use ffcrate::{
    AccessibilityAction, AccessibleNode, AccessibleRole, Action, ActionKind, Canvas, Color,
    DeepLinks, Event, ImageCrop, ImageFit, Key, Model, Modifiers, Point, PointerEvent,
    PointerPhase, Rect, RichDocument, Scene, Size, Ui, UiResponse, View, WindowCommand,
};
use std::{fmt, fs, io, path::Path};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TargetError {
    Missing,
    Ambiguous,
    Rejected,
}
impl fmt::Display for TargetError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Missing => "No visible element matches",
            Self::Ambiguous => "More than one visible element matches",
            Self::Rejected => "The visible element rejected this action",
        })
    }
}
impl std::error::Error for TargetError {}

pub struct Harness<S: Scene> {
    scene: S,
    model: Model,
    view: View,
    ui: Ui,
    size: Size,
    time: u64,
    canvas: Trace,
    commands: Vec<WindowCommand>,
    clipboard: Option<RichDocument>,
}

impl<S: Scene> Harness<S> {
    pub fn new(scene: S, model: Model, route: impl Into<String>, size: Size) -> Self {
        let mut host = Self {
            scene,
            model,
            view: View {
                window: 1,
                route: route.into(),
            },
            ui: Ui::new(),
            size,
            time: 0,
            canvas: Trace::default(),
            commands: Vec::new(),
            clipboard: None,
        };
        host.frame();
        host
    }

    pub fn model(&self) -> &Model {
        &self.model
    }
    pub fn view(&self) -> &View {
        &self.view
    }
    pub fn semantics(&self) -> &[AccessibleNode] {
        self.ui.accessibility_tree()
    }
    pub fn focused(&self) -> Option<u64> {
        self.ui.focused()
    }

    pub fn find(&self, role: AccessibleRole, name: &str) -> Result<&AccessibleNode, TargetError> {
        let mut matches = self
            .semantics()
            .iter()
            .filter(|item| item.role == role && item.name == name);
        let item = matches.next().ok_or(TargetError::Missing)?;
        if matches.next().is_some() {
            return Err(TargetError::Ambiguous);
        }
        Ok(item)
    }

    pub fn accessible(&mut self, id: u64, action: AccessibilityAction) -> Result<(), TargetError> {
        let response = self
            .ui
            .accessibility_action(id, action)
            .ok_or(TargetError::Rejected)?;
        self.respond(response);
        Ok(())
    }

    pub fn pointer(&mut self, phase: PointerPhase, point: Point, id: u32) {
        self.event(Event::Pointer(PointerEvent::new(
            id, phase, point, self.time,
        )));
    }

    pub fn tap(&mut self, id: u64) -> Result<(), TargetError> {
        let frame = self
            .ui
            .component_bounds(id)
            .or_else(|| {
                self.semantics()
                    .iter()
                    .find(|item| item.id == id)
                    .map(|item| item.frame)
            })
            .ok_or(TargetError::Missing)?;
        let center = Point::new(frame.x + frame.width / 2.0, frame.y + frame.height / 2.0);
        self.pointer(PointerPhase::Down, center, 1);
        self.pointer(PointerPhase::Up, center, 1);
        Ok(())
    }

    pub fn text(&mut self, text: impl Into<String>) {
        self.event(Event::Text(text.into()));
    }
    pub fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.event(Event::Key { key, modifiers });
    }
    pub fn scroll(&mut self, position: Point, dx: f32, dy: f32) {
        self.event(Event::Wheel { position, dx, dy });
    }
    pub fn tick(&mut self, milliseconds: u64) {
        self.time = self.time.saturating_add(milliseconds);
        self.event(Event::Tick(self.time));
    }

    pub fn resize(&mut self, size: Size) {
        self.size = size;
        self.frame();
    }
    pub fn navigate(&mut self, route: impl Into<String>) {
        self.view.route = route.into();
        self.frame();
    }
    pub fn take_commands(&mut self) -> Vec<WindowCommand> {
        std::mem::take(&mut self.commands)
    }

    /// Simulate a new process. Pass the application state you restored from storage.
    pub fn relaunch(&mut self, model: Model, route: impl Into<String>) {
        self.scene.unmount(&self.model, &self.view);
        self.model = model;
        self.view.route = route.into();
        self.ui = Ui::new();
        self.time = 0;
        self.canvas = Trace::default();
        self.commands.clear();
        self.clipboard = None;
        self.frame();
    }

    pub fn open_link(&mut self, links: &DeepLinks, url: &str) -> Result<(), TargetError> {
        links.parse(url).ok_or(TargetError::Rejected)?;
        let mut action = Action::new(0, links.action(), ActionKind::DeepLink);
        action.value = url.into();
        self.deliver(action);
        Ok(())
    }

    pub fn reply(&mut self, id: u64, reply: ffcrate::system::Reply) {
        let mut action = Action::new(0, id, ActionKind::System);
        action.value = reply.encode();
        self.deliver(action);
    }

    pub fn deliver(&mut self, action: Action) {
        self.dispatch(action);
        self.frame();
    }

    pub fn event(&mut self, event: Event) {
        let response = self.ui.event(event);
        self.respond(response);
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut lines = self.canvas.lines.clone();
        lines.extend(
            self.semantics()
                .iter()
                .map(|item| format!("semantic {item:?}")),
        );
        Snapshot(lines.join("\n"))
    }

    fn dispatch(&mut self, mut action: Action) {
        action.window = self.view.window;
        action.route.clone_from(&self.view.route);
        self.scene
            .update(&mut self.model, &action, &mut self.commands);
    }

    fn respond(&mut self, response: UiResponse) {
        for action in response.actions {
            self.dispatch(action);
        }
        if let Some(text) = response.clipboard {
            self.clipboard = response
                .rich_clipboard
                .or_else(|| Some(RichDocument::new().text(text)));
        }
        if response.request_paste
            && let Some(document) = &self.clipboard
        {
            let paste = self.ui.event(Event::Paste(document.clone()));
            for action in paste.actions {
                self.dispatch(action);
            }
        }
        if let Some(url) = response.open_browser {
            self.commands.push(WindowCommand::OpenBrowser(url));
        }
        self.frame();
    }

    fn frame(&mut self) {
        let mut external = Vec::new();
        for _ in 0..32 {
            self.canvas.lines.clear();
            let node = self.model.render(&self.scene, &self.view);
            self.ui.paint(&node, self.size, &mut self.canvas);
            self.scene
                .commit(&self.model, &self.view, &mut self.commands);
            let mut redraw = false;
            for command in std::mem::take(&mut self.commands) {
                match command {
                    WindowCommand::FocusWidget {
                        window,
                        target,
                        select_all,
                    } if window == self.view.window => {
                        self.ui.focus_widget(target, select_all);
                    }
                    WindowCommand::Edit {
                        window,
                        target,
                        command,
                    } if window == self.view.window => {
                        for action in self.ui.edit_rich(target, command).actions {
                            redraw = true;
                            self.dispatch(action);
                        }
                    }
                    WindowCommand::CopyText(text) => {
                        self.clipboard = Some(RichDocument::new().text(text))
                    }
                    command => external.push(command),
                }
            }
            if !redraw && self.commands.is_empty() {
                break;
            }
        }
        external.append(&mut self.commands);
        self.commands = external;
    }
}

impl<S: Scene> Drop for Harness<S> {
    fn drop(&mut self) {
        self.scene.unmount(&self.model, &self.view);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot(String);
impl Snapshot {
    pub fn text(&self) -> &str {
        &self.0
    }
    pub fn save(&self, path: impl AsRef<Path>) -> io::Result<()> {
        fs::write(path, &self.0)
    }
    pub fn compare(&self, expected: &str) -> Result<(), Difference> {
        let mut first = self.0.lines();
        let mut second = expected.lines();
        for number in 1.. {
            let (actual, expected) = (first.next(), second.next());
            if actual != expected {
                return Err(Difference {
                    line: number,
                    actual: actual.map(str::to_owned),
                    expected: expected.map(str::to_owned),
                });
            }
            if actual.is_none() {
                break;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    pub line: usize,
    pub actual: Option<String>,
    pub expected: Option<String>,
}
impl fmt::Display for Difference {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "Frame differs at line {}: expected {:?}, got {:?}",
            self.line, self.expected, self.actual
        )
    }
}
impl std::error::Error for Difference {}

/// Count changed RGBA pixels with a per-channel comparison threshold.
pub fn changed_pixels(
    a: &ffcrate::image::Image,
    b: &ffcrate::image::Image,
    tolerance: u8,
) -> Option<usize> {
    if (a.width(), a.height()) != (b.width(), b.height()) {
        return None;
    }
    Some(
        a.pixels()
            .chunks_exact(4)
            .zip(b.pixels().chunks_exact(4))
            .filter(|(left, right)| {
                left.iter()
                    .zip(*right)
                    .any(|(&left, &right)| left.abs_diff(right) > tolerance)
            })
            .count(),
    )
}

#[derive(Default)]
struct Trace {
    lines: Vec<String>,
}

impl Canvas for Trace {
    fn fill(&mut self, rect: Rect, color: Color, radius: f32) {
        self.lines
            .push(format!("fill {rect:?} {color:?} {radius:.3}"));
    }
    fn text(&mut self, at: Point, text: &str, font: &str, size: f32, bold: bool, color: Color) {
        self.lines.push(format!(
            "text {at:?} {text:?} {font:?} {size:.3} {bold} {color:?}"
        ));
    }
    fn measure_text(&mut self, text: &str, _: &str, size: f32, _: bool) -> f32 {
        text.chars().count() as f32 * size * 0.53
    }
    fn image(&mut self, rect: Rect, path: &str, fit: ImageFit) {
        self.lines.push(format!("image {rect:?} {path:?} {fit:?}"));
    }
    fn cropped_image(&mut self, rect: Rect, path: &str, fit: ImageFit, crop: ImageCrop) {
        self.lines
            .push(format!("image {rect:?} {path:?} {fit:?} {crop:?}"));
    }
    fn push_clip(&mut self, rect: Rect) {
        self.lines.push(format!("clip {rect:?}"));
    }
    fn pop_clip(&mut self) {
        self.lines.push("restore".into());
    }
}
