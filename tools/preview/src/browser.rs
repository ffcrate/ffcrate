//! Canvas 2D and the small Wasm ABI used by `browser.mjs`.
use ffcrate::{
    Action, ActionKind, Affine, Canvas, Color, Event, FontTraits, ImageCrop, ImageFit, Key, Model,
    Modifiers, Point, PointerEvent, PointerPhase, Rect, Scene, Theme, UiResponse, WindowCommand,
    WorkletCommand,
};

use crate::{Device, Orientation, Preview};

#[link(wasm_import_module = "ffcrate_canvas")]
unsafe extern "C" {
    fn begin();
    fn text_direction(right_to_left: u32);
    fn finish();
    fn fill(x: f32, y: f32, w: f32, h: f32, rgba: u32, radius: f32);
    fn ellipse(x: f32, y: f32, w: f32, h: f32, rgba: u32);
    fn clip(x: f32, y: f32, w: f32, h: f32, radius: f32);
    fn unclip();
    fn scale_canvas(anchor_x: f32, anchor_y: f32, x: f32, y: f32);
    fn transform_canvas(a: f32, b: f32, c: f32, d: f32, tx: f32, ty: f32);
    fn blur(x: f32, y: f32, w: f32, h: f32, radius: f32, corners: f32, tint: u32);
    fn text(
        x: f32,
        y: f32,
        value: *const u8,
        len: usize,
        font: *const u8,
        font_len: usize,
        size: f32,
        traits: u32,
        rgba: u32,
    );
    fn measure(
        value: *const u8,
        len: usize,
        font: *const u8,
        font_len: usize,
        size: f32,
        traits: u32,
    ) -> f32;
    fn glyph(
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        code: u32,
        font: *const u8,
        font_len: usize,
        size: f32,
        rgba: u32,
    );
    fn image(
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        source: *const u8,
        len: usize,
        fit: u32,
        sx: f32,
        sy: f32,
        sw: f32,
        sh: f32,
        opacity: f32,
    );
    fn clipboard(value: *const u8, len: usize);
    fn host_command(kind: u32, value: *const u8, len: usize);
}

fn rgba(c: Color) -> u32 {
    u32::from_be_bytes([c.r, c.g, c.b, c.a])
}

fn flags(traits: FontTraits) -> u32 {
    u32::from(traits.bold) | (u32::from(traits.italic) << 1) | (u32::from(traits.monospace) << 2)
}

pub struct BrowserCanvas;

impl Canvas for BrowserCanvas {
    fn push_transform(&mut self, value: Affine) -> bool {
        unsafe { transform_canvas(value.a, value.b, value.c, value.d, value.tx, value.ty) };
        true
    }
    fn pop_transform(&mut self) {
        self.pop_clip();
    }
    fn set_text_direction(&mut self, right_to_left: bool) {
        unsafe { text_direction(u32::from(right_to_left)) }
    }

    fn fill(&mut self, r: Rect, color: Color, radius: f32) {
        unsafe { fill(r.x, r.y, r.width, r.height, rgba(color), radius) }
    }

    fn text(&mut self, at: Point, value: &str, font: &str, size: f32, bold: bool, color: Color) {
        self.styled_text(
            at,
            value,
            font,
            size,
            FontTraits {
                bold,
                ..Default::default()
            },
            color,
        );
    }

    fn measure_text(&mut self, value: &str, font: &str, size: f32, bold: bool) -> f32 {
        self.measure_styled_text(
            value,
            font,
            size,
            FontTraits {
                bold,
                ..Default::default()
            },
        )
    }

    fn styled_text(
        &mut self,
        at: Point,
        value: &str,
        font: &str,
        size: f32,
        traits: FontTraits,
        color: Color,
    ) {
        unsafe {
            text(
                at.x,
                at.y,
                value.as_ptr(),
                value.len(),
                font.as_ptr(),
                font.len(),
                size,
                flags(traits),
                rgba(color),
            )
        }
    }

    fn measure_styled_text(
        &mut self,
        value: &str,
        font: &str,
        size: f32,
        traits: FontTraits,
    ) -> f32 {
        unsafe {
            measure(
                value.as_ptr(),
                value.len(),
                font.as_ptr(),
                font.len(),
                size,
                flags(traits),
            )
        }
    }

    fn glyph(&mut self, r: Rect, code: char, font: &str, size: f32, color: Color) {
        unsafe {
            glyph(
                r.x,
                r.y,
                r.width,
                r.height,
                code as u32,
                font.as_ptr(),
                font.len(),
                size,
                rgba(color),
            )
        }
    }

    fn image(&mut self, r: Rect, source: &str, fit: ImageFit) {
        self.image_opacity(r, source, fit, ImageCrop::FULL, 1.);
    }

    fn cropped_image(&mut self, r: Rect, source: &str, fit: ImageFit, crop: ImageCrop) {
        self.image_opacity(r, source, fit, crop, 1.);
    }

    fn image_opacity(
        &mut self,
        r: Rect,
        source: &str,
        fit: ImageFit,
        crop: ImageCrop,
        opacity: f32,
    ) {
        let fit = match fit {
            ImageFit::Contain => 0,
            ImageFit::Cover => 1,
            ImageFit::Stretch => 2,
            ImageFit::None => 3,
            ImageFit::ScaleDown => 4,
        };
        unsafe {
            image(
                r.x,
                r.y,
                r.width,
                r.height,
                source.as_ptr(),
                source.len(),
                fit,
                crop.x,
                crop.y,
                crop.width,
                crop.height,
                opacity,
            )
        }
    }

    fn backdrop_blur(&mut self, r: Rect, radius: f32, corners: f32, tint: Color) {
        unsafe { blur(r.x, r.y, r.width, r.height, radius, corners, rgba(tint)) }
    }

    fn push_clip(&mut self, r: Rect) {
        self.push_rounded_clip(r, 0.);
    }

    fn push_rounded_clip(&mut self, r: Rect, radius: f32) {
        unsafe { clip(r.x, r.y, r.width, r.height, radius) }
    }

    fn ellipse(&mut self, r: Rect, color: Color) {
        unsafe { ellipse(r.x, r.y, r.width, r.height, rgba(color)) }
    }

    fn push_scale(&mut self, anchor: Point, x: f32, y: f32) {
        unsafe { scale_canvas(anchor.x, anchor.y, x, y) }
    }

    fn pop_scale(&mut self) {
        unsafe { unclip() }
    }

    fn pop_clip(&mut self) {
        unsafe { unclip() }
    }
}

#[doc(hidden)]
pub struct BrowserSession<S: Scene> {
    mount: fn(&str) -> (S, Model, String),
    preview: Option<Preview<S>>,
    input: Vec<u8>,
}

/// Browser adapter operation IDs. Keep in sync with `browser.mjs`.
#[doc(hidden)]
pub mod op {
    pub const MOUNT: u32 = 0;
    pub const CONFIGURE: u32 = 1;
    pub const DIMENSION: u32 = 2;
    pub const OPTION: u32 = 3;
    pub const FRAME: u32 = 4;
    pub const POINTER: u32 = 5;
    pub const WHEEL: u32 = 6;
    pub const KEY: u32 = 7;
    pub const TEXT: u32 = 8;
    pub const BLUR: u32 = 9;
    pub const CONTEXT: u32 = 10;
    pub const FOCUS: u32 = 11;
    pub const MAGNIFY: u32 = 12;
    pub const UNMOUNT: u32 = 13;
    pub const WORKLET: u32 = 14;
    pub const LABELS: u32 = 15;
    pub const ACTION: u32 = 16;
}

const KEYS: [Key; 20] = [
    Key::Tab,
    Key::Enter,
    Key::Escape,
    Key::Space,
    Key::Left,
    Key::Right,
    Key::Up,
    Key::Down,
    Key::Home,
    Key::End,
    Key::Backspace,
    Key::Delete,
    Key::A,
    Key::C,
    Key::V,
    Key::X,
    Key::Z,
    Key::Y,
    Key::PageUp,
    Key::PageDown,
];

impl<S: Scene> BrowserSession<S> {
    pub const fn new(mount: fn(&str) -> (S, Model, String)) -> Self {
        Self {
            mount,
            preview: None,
            input: Vec::new(),
        }
    }

    pub fn input(&mut self, length: usize) -> *mut u8 {
        if length > 1_048_576 {
            self.input.clear();
            return std::ptr::null_mut();
        }
        self.input.resize(length, 0);
        self.input.as_mut_ptr()
    }

    pub fn invoke(&mut self, operation: u32, [a, b, c, d, e, f]: [f64; 6]) -> f64 {
        if operation == op::MOUNT {
            let value = std::str::from_utf8(&self.input).unwrap_or_default();
            let (scene, model, route) = (self.mount)(value);
            let viewport = Device::Canvas.viewport(Orientation::Portrait);
            self.preview = Some(Preview::new(scene, model, route, viewport, Theme::Light));
        }
        if operation == op::UNMOUNT {
            self.preview = None;
        }
        let Some(preview) = &mut self.preview else {
            return 0.;
        };
        match operation {
            op::CONFIGURE => {
                let device = match a as u32 {
                    0 => Device::Mac,
                    1 => Device::Windows,
                    2 => Device::Ios,
                    3 => Device::Android,
                    _ => Device::Canvas,
                };
                let orientation = if b == 0. {
                    Orientation::Portrait
                } else {
                    Orientation::Landscape
                };
                let mut viewport = device.viewport(orientation);
                if device == Device::Canvas {
                    viewport.size.width = (e as f32).clamp(240., 1600.);
                    viewport.size.height = (f as f32).clamp(180., 1200.);
                }
                preview.configure(
                    viewport,
                    if c == 0. { Theme::Light } else { Theme::Dark },
                    d != 0.,
                );
            }
            op::DIMENSION => {
                let viewport = preview.viewport();
                let area = viewport.content();
                return f64::from(
                    [
                        viewport.size.width,
                        viewport.size.height,
                        area.x,
                        area.y,
                        area.width,
                        area.height,
                    ]
                    .get(a as usize)
                    .copied()
                    .unwrap_or_default(),
                );
            }
            op::OPTION => {
                if let Ok(value) = std::str::from_utf8(&self.input)
                    && let Some((name, value)) = value.split_once('\0')
                    && name.len() <= 64
                    && value.len() <= 1024
                {
                    let model = preview.model_mut();
                    model.set(format!("knob:{name}"), value);
                    let revision = model.number(&format!("knob-revision:{name}"));
                    model.set(
                        format!("knob-revision:{name}"),
                        revision.saturating_add(1).to_string(),
                    );
                }
            }
            op::LABELS => {
                if let Ok(catalog) = std::str::from_utf8(&self.input) {
                    preview.labels = crate::copy::Labels::new(catalog);
                    preview.invalidate();
                }
            }
            op::ACTION => {
                if let Ok(packet) = std::str::from_utf8(&self.input) {
                    let mut fields = packet.splitn(3, '\0');
                    let kind = match fields.next() {
                        Some("press") => Some(ActionKind::Press),
                        Some("change") => Some(ActionKind::Change),
                        Some("system") => Some(ActionKind::System),
                        _ => None,
                    };
                    if let (Some(kind), Some(id), Some(value)) = (
                        kind,
                        fields.next().and_then(|id| id.parse().ok()),
                        fields.next(),
                    ) {
                        let limit = if kind == ActionKind::System {
                            ffcrate::system::MAX_PACKET_BYTES
                        } else {
                            1024
                        };
                        if value.len() > limit {
                            return 0.;
                        }
                        let mut action = Action::new(0, id, kind);
                        action.value = value.to_owned();
                        preview.apply_response(
                            &mut UiResponse {
                                actions: vec![action],
                                ..UiResponse::default()
                            },
                            false,
                        );
                    }
                }
            }
            op::FRAME => {
                dispatch(preview, Event::Tick(a as u64));
                if b != 0. {
                    preview.request_paint();
                }
                if preview.needs_paint() {
                    unsafe { begin() };
                    preview.paint(&mut BrowserCanvas);
                    unsafe { finish() };
                    send_commands(preview);
                    return 1.;
                }
            }
            op::POINTER => {
                let phase = match b as u32 {
                    0 => PointerPhase::Down,
                    1 => PointerPhase::Move,
                    2 => PointerPhase::Up,
                    _ => PointerPhase::Cancel,
                };
                dispatch(
                    preview,
                    Event::Pointer(PointerEvent::new(
                        a as u32,
                        phase,
                        Point::new(c as f32, d as f32),
                        e as u64,
                    )),
                );
            }
            op::WHEEL => {
                return f64::from(dispatch(
                    preview,
                    Event::Wheel {
                        position: Point::new(a as f32, b as f32),
                        dx: c as f32,
                        dy: d as f32,
                    },
                ));
            }
            op::KEY => {
                if let Some(&key) = KEYS.get(a as usize) {
                    dispatch(
                        preview,
                        Event::Key {
                            key,
                            modifiers: Modifiers {
                                shift: b != 0.,
                                shortcut: c != 0.,
                            },
                        },
                    );
                }
            }
            op::TEXT => {
                if let Ok(value) = std::str::from_utf8(&self.input) {
                    dispatch(preview, Event::Text(value.to_owned()));
                }
            }
            op::BLUR => {
                dispatch(preview, Event::Blur);
            }
            op::CONTEXT => {
                dispatch(preview, Event::ContextMenu(Point::new(a as f32, b as f32)));
            }
            op::FOCUS => return f64::from(preview.ui().accepts_text()),
            op::MAGNIFY => {
                dispatch(
                    preview,
                    Event::Magnify {
                        position: Point::new(a as f32, b as f32),
                        scale: c as f32,
                    },
                );
            }
            op::WORKLET => {
                if let Some(action) = worklet_result(&self.input) {
                    preview.apply_response(
                        &mut UiResponse {
                            actions: vec![action],
                            ..UiResponse::default()
                        },
                        false,
                    );
                }
            }
            _ => {}
        }
        send_commands(preview);
        0.
    }
}

fn worklet_result(input: &[u8]) -> Option<Action> {
    let mut parts = std::str::from_utf8(input).ok()?.splitn(3, '\0');
    let kind = match parts.next()? {
        "started" => ActionKind::WorkletStarted,
        "progress" => ActionKind::WorkletProgress,
        "done" => ActionKind::WorkletSucceeded,
        "error" => ActionKind::WorkletFailed,
        "cancelled" => ActionKind::WorkletCancelled,
        "stopped" => ActionKind::WorkletStopped,
        _ => return None,
    };
    let id = parts.next()?.parse().ok()?;
    let mut action = Action::new(id, id, kind);
    action.value = parts.next()?.to_owned();
    Some(action)
}

fn dispatch<S: Scene>(preview: &mut Preview<S>, event: Event) -> bool {
    let response = preview.dispatch(event);
    if let Some(value) = response.clipboard {
        unsafe { clipboard(value.as_ptr(), value.len()) };
    }
    if let Some(control) = response.window_control {
        let message = format!("{control:?}");
        unsafe { host_command(1, message.as_ptr(), message.len()) };
    }
    response.redraw
}

fn send_commands<S: Scene>(preview: &mut Preview<S>) {
    for command in preview.take_host_commands() {
        match command {
            WindowCommand::CopyText(value) => unsafe { clipboard(value.as_ptr(), value.len()) },
            WindowCommand::OpenBrowser(url) => unsafe { host_command(0, url.as_ptr(), url.len()) },
            WindowCommand::System(request) => {
                if preview.model().get("knob:host-system") == "yes" {
                    let message = format!("{}\0{}", request.action, request.encode());
                    unsafe { host_command(3, message.as_ptr(), message.len()) };
                    continue;
                }
                let mut action = Action::new(request.action, request.action, ActionKind::System);
                action.value = ffcrate::system::Reply::unavailable(request.operation()).encode();
                preview.apply_response(
                    &mut UiResponse {
                        actions: vec![action],
                        ..UiResponse::default()
                    },
                    false,
                );
            }
            WindowCommand::Worklet(command) => {
                let message = match command {
                    WorkletCommand::Spawn {
                        lane,
                        program,
                        name,
                    } => format!("spawn\0{lane}\0{program}\0{name}"),
                    WorkletCommand::Run { lane, input } => format!("run\0{lane}\0{input}"),
                    WorkletCommand::Cancel(lane) => format!("cancel\0{lane}\0"),
                    WorkletCommand::Stop(lane) => format!("stop\0{lane}\0"),
                };
                unsafe { host_command(2, message.as_ptr(), message.len()) };
            }
            command => {
                let message = format!("{command:?}");
                unsafe { host_command(1, message.as_ptr(), message.len()) };
            }
        }
    }
}

/// Export the ABI for a custom Scene factory `fn(&str) -> (Scene, Model, String)`.
/// Call once in the Wasm `cdylib` that will be passed to `createDevicePreview`.
#[macro_export]
macro_rules! browser_preview {
    ($scene:ty, $mount:path) => {
        std::thread_local! {
            static FFCRATE_PREVIEW: std::cell::RefCell<$crate::browser::BrowserSession<$scene>> =
                const { std::cell::RefCell::new($crate::browser::BrowserSession::new($mount)) };
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn ffp_version() -> u32 {
            1
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn ffp_input(length: usize) -> *mut u8 {
            FFCRATE_PREVIEW.with(|session| session.borrow_mut().input(length))
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn ffp_invoke(
            op: u32,
            a: f64,
            b: f64,
            c: f64,
            d: f64,
            e: f64,
            f: f64,
        ) -> f64 {
            FFCRATE_PREVIEW.with(|session| session.borrow_mut().invoke(op, [a, b, c, d, e, f]))
        }
    };
}
