use super::*;
use crate::system::{Operation, Reply, Status};
use std::{ffi::CString, sync::OnceLock};

const GL_CLASS: &str = "FFCrateGLSurface";
const FRAME: [f32; 20] = [
    0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0,
    1.0,
];

#[repr(C)]
struct PixelFormat {
    size: u16,
    version: u16,
    flags: u32,
    kind: u8,
    color: u8,
    color_channels: [u8; 8],
    accum: [u8; 5],
    depth: u8,
    stencil: u8,
    auxiliary: u8,
    layer: u8,
    reserved: u8,
    masks: [u32; 3],
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetDC(window: Handle) -> Handle;
    fn ReleaseDC(window: Handle, dc: Handle) -> i32;
    fn SetWindowRgn(window: Handle, region: Handle, redraw: i32) -> i32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn ChoosePixelFormat(dc: Handle, format: *const PixelFormat) -> i32;
    fn SetPixelFormat(dc: Handle, index: i32, format: *const PixelFormat) -> i32;
    fn SwapBuffers(dc: Handle) -> i32;
    fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> Handle;
}
#[link(name = "opengl32")]
unsafe extern "system" {
    fn wglCreateContext(dc: Handle) -> Handle;
    fn wglMakeCurrent(dc: Handle, context: Handle) -> i32;
    fn wglDeleteContext(context: Handle) -> i32;
    fn wglGetProcAddress(name: *const i8) -> Handle;
    fn glViewport(x: i32, y: i32, width: i32, height: i32);
    fn glClearColor(red: f32, green: f32, blue: f32, alpha: f32);
    fn glEnable(capability: u32);
    fn glClear(mask: u32);
    fn glDrawArrays(mode: u32, first: i32, count: i32);
}

macro_rules! gl_functions {
    ($($name:ident => ($($arg:ty),*) $(-> $result:ty)?),+ $(,)?) => {
        #[allow(non_snake_case)]
        struct Gl { $($name: unsafe extern "system" fn($($arg),*) $(-> $result)?),+ }
        impl Gl {
            unsafe fn load() -> Option<Self> {
                Some(Self { $($name: {
                    let name = concat!(stringify!($name), "\0");
                    let function = unsafe { wglGetProcAddress(name.as_ptr().cast()) };
                    if function as usize <= 3 || function as usize == usize::MAX { return None; }
                    unsafe { std::mem::transmute::<Handle, unsafe extern "system" fn($($arg),*) $(-> $result)?>(function) }
                }),+ })
            }
        }
    };
}

gl_functions! {
    glCreateShader => (u32) -> u32, glShaderSource => (u32, i32, *const *const i8, *const i32),
    glCompileShader => (u32), glGetShaderiv => (u32, u32, *mut i32), glGetShaderInfoLog => (u32, i32, *mut i32, *mut u8),
    glDeleteShader => (u32), glCreateProgram => () -> u32, glAttachShader => (u32, u32),
    glBindAttribLocation => (u32, u32, *const i8), glLinkProgram => (u32), glGetProgramiv => (u32, u32, *mut i32),
    glGetProgramInfoLog => (u32, i32, *mut i32, *mut u8), glDeleteProgram => (u32), glUseProgram => (u32),
    glGetUniformLocation => (u32, *const i8) -> i32, glUniformMatrix4fv => (i32, i32, u8, *const f32),
    glEnableVertexAttribArray => (u32), glVertexAttribPointer => (u32, i32, u32, u8, i32, *const c_void),
}

struct Surface {
    child: Handle,
    dc: Handle,
    context: Handle,
    gl: Gl,
    program: u32,
    vertices: Vec<f32>,
    frame: [f32; 20],
    geometry: Option<(WinRect, WinRect)>,
    visible: bool,
}
thread_local! { static SURFACES: RefCell<BTreeMap<(u64, u64), Surface>> = const { RefCell::new(BTreeMap::new()) }; }

struct Current;
impl Drop for Current {
    fn drop(&mut self) {
        unsafe { wglMakeCurrent(null_mut(), null_mut()) };
    }
}

fn current(dc: Handle, context: Handle) -> Option<Current> {
    (unsafe { wglMakeCurrent(dc, context) } != 0).then_some(Current)
}

unsafe extern "system" fn window_proc(
    child: Handle,
    message: u32,
    first: usize,
    second: isize,
) -> isize {
    if matches!(message, 0x0084 | 0x0014) {
        return if message == 0x0084 { -1 } else { 1 };
    }
    if message == 0x000F {
        let mut paint = std::mem::MaybeUninit::zeroed();
        unsafe { BeginPaint(child, paint.as_mut_ptr()) };
        SURFACES.with(|surfaces| {
            if let Ok(values) = surfaces.try_borrow()
                && let Some(surface) = values.values().find(|surface| surface.child == child)
            {
                surface.paint();
            }
        });
        unsafe { EndPaint(child, paint.as_ptr()) };
        return 0;
    }
    unsafe { DefWindowProcW(child, message, first, second) }
}

impl Surface {
    fn create(window: u64) -> Option<Self> {
        if handle(window).is_null() {
            return None;
        }
        let class_name = wide(GL_CLASS);
        let module = unsafe { GetModuleHandleW(null()) };
        static REGISTERED: OnceLock<bool> = OnceLock::new();
        if !*REGISTERED.get_or_init(|| {
            let class = WndClass {
                size: std::mem::size_of::<WndClass>() as u32,
                style: 0x20,
                procedure: Some(window_proc),
                class_extra: 0,
                window_extra: 0,
                module,
                large_icon: null_mut(),
                cursor: null_mut(),
                brush: null_mut(),
                menu: null(),
                name: class_name.as_ptr(),
                small_icon: null_mut(),
            };
            (unsafe { RegisterClassExW(&class) }) != 0
        }) {
            return None;
        }
        let child = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                null(),
                0x4400_0000,
                0,
                0,
                1,
                1,
                handle(window),
                null_mut(),
                module,
                null_mut(),
            )
        };
        if child.is_null() {
            return None;
        }
        let dc = unsafe { GetDC(child) };
        let format = PixelFormat {
            size: std::mem::size_of::<PixelFormat>() as u16,
            version: 1,
            flags: 0x25,
            kind: 0,
            color: 24,
            color_channels: [0; 8],
            accum: [0; 5],
            depth: 16,
            stencil: 0,
            auxiliary: 0,
            layer: 0,
            reserved: 0,
            masks: [0; 3],
        };
        let context = unsafe {
            let index = ChoosePixelFormat(dc, &format);
            if index != 0 && SetPixelFormat(dc, index, &format) != 0 {
                wglCreateContext(dc)
            } else {
                null_mut()
            }
        };
        let gl = if context.is_null() {
            None
        } else {
            current(dc, context).and_then(|_active| unsafe { Gl::load() })
        };
        let Some(gl) = gl else {
            unsafe {
                if !context.is_null() {
                    wglDeleteContext(context);
                }
                ReleaseDC(child, dc);
                DestroyWindow(child);
            }
            return None;
        };
        Some(Self {
            child,
            dc,
            context,
            gl,
            program: 0,
            vertices: Vec::new(),
            frame: FRAME,
            geometry: None,
            visible: false,
        })
    }

    fn paint(&self) {
        if self.program == 0 {
            return;
        }
        let Some(_active) = current(self.dc, self.context) else {
            return;
        };
        let mut size = WinRect::default();
        let gl = &self.gl;
        unsafe {
            GetClientRect(self.child, &mut size);
            glViewport(0, 0, size.right, size.bottom);
            glClearColor(self.frame[0], self.frame[1], self.frame[2], self.frame[3]);
            glEnable(0x0B71);
            glClear(0x4100);
            (gl.glUseProgram)(self.program);
            (gl.glEnableVertexAttribArray)(0);
            (gl.glEnableVertexAttribArray)(1);
            (gl.glVertexAttribPointer)(0, 3, 0x1406, 0, 28, self.vertices.as_ptr().cast());
            (gl.glVertexAttribPointer)(1, 4, 0x1406, 0, 28, self.vertices.as_ptr().add(3).cast());
            let uniform = (gl.glGetUniformLocation)(self.program, c"u_transform".as_ptr());
            if uniform >= 0 {
                (gl.glUniformMatrix4fv)(uniform, 1, 0, self.frame.as_ptr().add(4));
            }
            glDrawArrays(4, 0, (self.vertices.len() / 7) as i32);
            SwapBuffers(self.dc);
        }
    }

    fn upload(&mut self, vertex: &str, fragment: &str, vertices: Vec<f32>) -> Result<(), String> {
        let _active = current(self.dc, self.context).ok_or("Could not bind the GL surface")?;
        let gl = &self.gl;
        let vertex = compile(gl, 0x8B31, vertex)?;
        let fragment = compile(gl, 0x8B30, fragment)
            .inspect_err(|_| unsafe { (gl.glDeleteShader)(vertex) })?;
        unsafe {
            let program = (gl.glCreateProgram)();
            (gl.glAttachShader)(program, vertex);
            (gl.glAttachShader)(program, fragment);
            (gl.glBindAttribLocation)(program, 0, c"a_position".as_ptr());
            (gl.glBindAttribLocation)(program, 1, c"a_color".as_ptr());
            (gl.glLinkProgram)(program);
            (gl.glDeleteShader)(vertex);
            (gl.glDeleteShader)(fragment);
            let mut linked = 0;
            (gl.glGetProgramiv)(program, 0x8B82, &mut linked);
            if linked == 0 {
                let error = info_log(gl.glGetProgramInfoLog, program);
                (gl.glDeleteProgram)(program);
                return Err(error);
            }
            if self.program != 0 {
                (gl.glDeleteProgram)(self.program);
            }
            self.program = program;
            self.vertices = vertices;
            InvalidateRect(self.child, null(), 0);
        }
        Ok(())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            wglDeleteContext(self.context);
            ReleaseDC(self.child, self.dc);
            DestroyWindow(self.child);
        }
    }
}

#[allow(non_snake_case)]
fn compile(gl: &Gl, kind: u32, code: &str) -> Result<u32, String> {
    if code.len() > 4096 || code.is_empty() {
        return Err("Invalid GL shader source".into());
    }
    let mut translated = String::new();
    for (index, declaration) in code.split(';').enumerate() {
        if declaration.trim_start().starts_with("precision ") {
            continue;
        }
        if index != 0 && !translated.is_empty() {
            translated.push(';');
        }
        translated.push_str(declaration);
    }
    let translated = translated
        .replace("highp ", "")
        .replace("mediump ", "")
        .replace("lowp ", "");
    let source = CString::new(translated).map_err(|_| "Invalid GL shader encoding")?;
    unsafe {
        let shader = (gl.glCreateShader)(kind);
        (gl.glShaderSource)(shader, 1, &source.as_ptr(), null());
        (gl.glCompileShader)(shader);
        let mut accepted = 0;
        (gl.glGetShaderiv)(shader, 0x8B81, &mut accepted);
        if accepted != 0 {
            return Ok(shader);
        }
        let error = info_log(gl.glGetShaderInfoLog, shader);
        (gl.glDeleteShader)(shader);
        Err(error)
    }
}

fn info_log(read: unsafe extern "system" fn(u32, i32, *mut i32, *mut u8), object: u32) -> String {
    let mut text = [0; 2048];
    let mut length = 0;
    unsafe { read(object, text.len() as i32, &mut length, text.as_mut_ptr()) };
    String::from_utf8_lossy(&text[..(length as usize).min(text.len())]).into_owned()
}

pub(in super::super) fn request(window: u64, fields: &[String]) -> Reply {
    let fail = |message| Reply::error(Status::Failed, message);
    let [id, verb, args @ ..] = fields else {
        return fail("Invalid GL request");
    };
    let Ok(id) = id.parse::<u64>() else {
        return fail("Invalid GL surface ID");
    };
    let key = (window, id);
    SURFACES.with(|surfaces| {
        let mut surfaces = surfaces.borrow_mut();
        match (verb.as_str(), args) {
            ("close", []) => {
                surfaces.remove(&key);
                Reply::ready(Vec::new())
            }
            ("draw", [frame]) => {
                let frame = frame
                    .split(',')
                    .map(str::parse)
                    .collect::<Result<Vec<f32>, _>>()
                    .ok()
                    .and_then(|data| <[f32; 20]>::try_from(data).ok())
                    .filter(|data| data.iter().all(|value| value.is_finite()));
                let (Some(surface), Some(frame)) = (surfaces.get_mut(&key), frame) else {
                    return fail("Invalid GL frame or closed GL surface");
                };
                surface.frame = frame;
                unsafe { InvalidateRect(surface.child, null(), 0) };
                Reply::ready(Vec::new())
            }
            ("upload", [vertex, fragment, data]) => {
                let Some(bytes) = crate::system::wire::unhex(data).filter(|bytes| {
                    !bytes.is_empty() && bytes.len() <= 43008 && bytes.len() % 84 == 0
                }) else {
                    return fail("Invalid GL triangle batch");
                };
                let vertices = bytes
                    .chunks_exact(4)
                    .map(|chunk| f32::from_le_bytes(chunk.try_into().unwrap()))
                    .collect::<Vec<_>>();
                if vertices.iter().any(|value| !value.is_finite()) {
                    return fail("Invalid GL vertex");
                }
                if surfaces.len() >= 8 && !surfaces.contains_key(&key) {
                    return fail("The GL surface limit was reached");
                }
                let result = if let Some(surface) = surfaces.get_mut(&key) {
                    surface.upload(vertex, fragment, vertices)
                } else {
                    let Some(mut surface) = Surface::create(window) else {
                        return Reply::unavailable(Operation::GlSurface);
                    };
                    surface.upload(vertex, fragment, vertices).map(|()| {
                        surfaces.insert(key, surface);
                    })
                };
                result.map_or_else(
                    |error| Reply::error(Status::Failed, error),
                    |()| Reply::ready(Vec::new()),
                )
            }
            _ => fail("Invalid GL command"),
        }
    })
}

pub(in super::super) fn close_window(window: u64) {
    SURFACES.with(|surfaces| {
        surfaces
            .borrow_mut()
            .retain(|(owner, _), _| *owner != window)
    });
}

pub(in super::super) fn place(window: u64, placements: impl Iterator<Item = (u64, Rect, Rect)>) {
    if handle(window).is_null() {
        return;
    }
    let scale = (unsafe { GetDpiForWindow(handle(window)) }.max(96) as f32) / 96.0;
    let to_rect = |area: Rect| WinRect {
        left: (area.x * scale).round() as i32,
        top: (area.y * scale).round() as i32,
        right: ((area.x + area.width) * scale).round() as i32,
        bottom: ((area.y + area.height) * scale).round() as i32,
    };
    let positions = placements
        .map(|(id, frame, clip)| (id, (to_rect(frame), to_rect(clip))))
        .collect::<BTreeMap<_, _>>();
    SURFACES.with(|surfaces| {
        for ((owner, id), surface) in surfaces.borrow_mut().iter_mut() {
            if *owner != window {
                continue;
            }
            let Some(&(frame, clip)) = positions.get(id) else {
                if surface.visible {
                    unsafe { ShowWindow(surface.child, 0) };
                    surface.visible = false;
                }
                continue;
            };
            if surface.geometry != Some((frame, clip)) || !surface.visible {
                unsafe {
                    let region = CreateRectRgn(
                        clip.left - frame.left,
                        clip.top - frame.top,
                        clip.right - frame.left,
                        clip.bottom - frame.top,
                    );
                    if !region.is_null() && SetWindowRgn(surface.child, region, 0) == 0 {
                        DeleteObject(region);
                    }
                    SetWindowPos(
                        surface.child,
                        null_mut(),
                        frame.left,
                        frame.top,
                        (frame.right - frame.left).max(1),
                        (frame.bottom - frame.top).max(1),
                        SWP_NOZORDER | SWP_NOACTIVATE | 0x0040,
                    );
                    InvalidateRect(surface.child, null(), 0);
                }
                surface.geometry = Some((frame, clip));
                surface.visible = true;
            }
        }
    });
}
