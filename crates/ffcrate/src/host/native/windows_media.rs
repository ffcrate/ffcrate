#[cfg(feature = "video")]
use super::Rect;
use super::{
    BeginPaint, CreateWindowExW, DefWindowProcW, DeleteObject, DestroyWindow, EndPaint, FillRect,
    GetClientRect, GetModuleHandleW, GetMonitorInfoW, GetStockObject, GetWindowLongPtrW, Handle,
    InvalidateRect, LoadCursorW, MONITOR_DEFAULTTONEAREST, Monitor, MonitorFromWindow,
    PostMessageW, RefCell, RegisterClassExW, STYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, USERDATA, WM_NCHITTEST, WS_POPUP, WinRect,
    WndClass, handle, null, null_mut, wide,
};
use crate::system::{Operation, Reply, Request, Status};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};

#[path = "windows_media/abi.rs"]
mod abi;
#[path = "windows_media/session.rs"]
mod session;
pub(super) use session::COMMAND as MEDIA_COMMAND;

pub(super) const MEDIA_CHANGED: u32 = 0x8470;
pub(super) const EXIT_FULLSCREEN: u32 = 0x8471;
const CLASS: &str = "FFCrate_MediaSurface";
const WS_CHILD: u32 = 0x4000_0000;
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
const GWLP_HWNDPARENT: i32 = -8;
const SWP_SHOWWINDOW: u32 = 0x0040;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLastError() -> u32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn SetParent(window: Handle, parent: Handle) -> Handle;
    fn SetWindowRgn(window: Handle, region: Handle, redraw: i32) -> i32;
    fn SetFocus(window: Handle) -> Handle;
}
#[link(name = "shlwapi")]
unsafe extern "system" {
    fn UrlCreateFromPathW(path: *const u16, url: *mut u16, chars: *mut u32, flags: u32) -> i32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> Handle;
}

#[derive(Default)]
struct Runtime {
    players: BTreeMap<(u64, u64), Player>,
    sessions: BTreeMap<u64, (u64, session::MediaSession)>,
    last_publication: Option<Instant>,
    foundation: Option<abi::Foundation>,
}

thread_local! {
    static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::default());
}

struct Player {
    engine: abi::Engine,
    surface: Option<Surface>,
    pending: Option<Start>,
    started: bool,
    start_failed: bool,
}

struct Start {
    seek: Option<f64>,
    play: bool,
}

pub(in super::super) fn capabilities() -> impl Iterator<Item = Operation> {
    let available = RUNTIME.with(|runtime| {
        runtime
            .try_borrow_mut()
            .ok()
            .is_some_and(|mut runtime| runtime.foundation().is_some())
    });
    [
        Operation::PlayerOpen,
        Operation::PlayerControl,
        Operation::PlayerStatus,
        Operation::PlayerClose,
    ]
    .into_iter()
    .filter(move |_| available)
}

impl Runtime {
    fn foundation(&mut self) -> Option<&abi::Foundation> {
        if self.foundation.is_none() {
            self.foundation = abi::Foundation::start();
        }
        self.foundation.as_ref()
    }

    fn media_session(&mut self, window: u64, id: u64, fields: &[String]) -> Reply {
        if matches!(fields, [_, _, enabled] if enabled == "0") {
            if self
                .sessions
                .get(&window)
                .is_some_and(|(owner, _)| *owner == id)
            {
                self.sessions.remove(&window);
            }
            return Reply::ready(Vec::new());
        }
        let [_, _, enabled, title, artist, album] = fields else {
            return failed("Invalid media metadata");
        };
        if enabled != "1" {
            return failed("Invalid media session control");
        }
        let Some(player) = self.players.get(&(window, id)) else {
            return failed("Media player is not open");
        };
        let video = player.surface.is_some();
        if let Some((owner, session)) = self.sessions.get(&window)
            && *owner == id
        {
            return success(session.metadata(video, title, artist, album));
        }
        self.sessions.remove(&window);
        match session::MediaSession::new(handle(window), video, title, artist, album) {
            Ok(session) => {
                player.publish(&session);
                self.sessions.insert(window, (id, session));
                Reply::ready(Vec::new())
            }
            Err(error) => failed(super::windows_com::message(error)),
        }
    }

    fn publish(&self, window: u64) {
        if let Some((id, session)) = self.sessions.get(&window)
            && let Some(player) = self.players.get(&(window, *id))
        {
            player.publish(session);
        }
    }
}

fn failed(message: impl Into<String>) -> Reply {
    Reply::error(Status::Failed, message)
}

fn success(result: Result<(), i32>) -> Reply {
    match result {
        Ok(()) => Reply::ready(Vec::new()),
        Err(code) => failed(format!("Media Foundation returned 0x{:08x}", code as u32)),
    }
}

pub(in super::super) fn execute(window: u64, request: &Request) -> Reply {
    let Some(id) = request
        .fields()
        .first()
        .and_then(|value| value.parse::<u64>().ok())
    else {
        return failed("Invalid media player identity");
    };
    RUNTIME.with(|runtime| {
        let Ok(mut runtime) = runtime.try_borrow_mut() else {
            return failed("Media player is busy");
        };
        let key = (window, id);
        match request.operation() {
            Operation::PlayerOpen => {
                let [_, kind, source, autoplay, looping, muted, seek, inline] = request.fields()
                else {
                    return failed("Invalid media playback request");
                };
                let video = match kind.as_str() {
                    #[cfg(feature = "video")]
                    "video" => true,
                    #[cfg(feature = "audio")]
                    "audio" => false,
                    _ => return Reply::unavailable(request.operation()),
                };
                let Some(url) = source_url(source) else {
                    return failed("Expected a file path or media URL");
                };
                let owner = handle(window);
                if owner.is_null() {
                    return failed("Media window is unavailable");
                }
                let Some(foundation) = runtime.foundation() else {
                    return Reply::unavailable(request.operation());
                };
                let surface = if video {
                    let Some(surface) = Surface::new(owner) else {
                        return failed("Could not create the video surface");
                    };
                    Some(surface)
                } else {
                    None
                };
                let engine = match foundation
                    .engine(owner, surface.as_ref().map(|surface| surface.window))
                {
                    Ok(engine) => engine,
                    Err(error) => return success(Err(error)),
                };
                if let Err(error) = engine.source(&url, looping == "1", muted == "1") {
                    return success(Err(error));
                }
                let mut player = Player {
                    engine,
                    surface,
                    pending: Some(Start {
                        seek: milliseconds(seek),
                        play: autoplay == "1",
                    }),
                    started: false,
                    start_failed: false,
                };
                if video && inline != "inline" && !player.fullscreen(true) {
                    return failed("Could not present the video fullscreen");
                }
                player.advance();
                if runtime
                    .sessions
                    .get(&window)
                    .is_some_and(|(owner, _)| *owner == id)
                {
                    runtime.sessions.remove(&window);
                }
                runtime.players.insert(key, player);
                unsafe {
                    InvalidateRect(owner, null(), 0);
                }
                Reply::ready(Vec::new())
            }
            Operation::PlayerClose => {
                if runtime
                    .sessions
                    .get(&window)
                    .is_some_and(|(owner, _)| *owner == id)
                {
                    runtime.sessions.remove(&window);
                }
                runtime.players.remove(&key);
                Reply::ready(Vec::new())
            }
            Operation::PlayerControl | Operation::PlayerStatus => {
                if request
                    .fields()
                    .get(1)
                    .is_some_and(|command| command == "media_session")
                {
                    return runtime.media_session(window, id, request.fields());
                }
                let Some(player) = runtime.players.get_mut(&key) else {
                    return failed("Media player is not open");
                };
                player.advance();
                if request.operation() == Operation::PlayerStatus {
                    return player.status();
                }
                let [_, command, value] = request.fields() else {
                    return failed("Invalid media control");
                };
                let result = player.control(command, value);
                runtime.publish(window);
                result
            }
            _ => Reply::unavailable(request.operation()),
        }
    })
}

fn source_url(path: &str) -> Option<String> {
    if path.is_empty() || path.len() > 8192 || path.chars().any(char::is_control) {
        return None;
    }
    if ["https://", "http://", "file://"]
        .into_iter()
        .any(|prefix| path.starts_with(prefix))
    {
        return Some(path.to_owned());
    }
    if !Path::new(path).is_absolute() {
        return None;
    }
    let mut buffer = vec![0_u16; 24_576];
    let mut chars = buffer.len() as u32;
    let status =
        unsafe { UrlCreateFromPathW(wide(path).as_ptr(), buffer.as_mut_ptr(), &mut chars, 0) };
    if status < 0 {
        return None;
    }
    let len = buffer.iter().position(|code| *code == 0)?;
    String::from_utf16(&buffer[..len]).ok()
}

fn milliseconds(value: &str) -> Option<f64> {
    value.parse::<u64>().ok().map(|ms| ms as f64 / 1000.0)
}

fn time_field(seconds: f64) -> Option<String> {
    (seconds.is_finite() && seconds >= 0.0).then(|| ((seconds * 1000.0).round() as u64).to_string())
}

impl Player {
    fn publish(&self, session: &session::MediaSession) {
        let state = if self.engine.failed() || self.start_failed {
            0
        } else if !self.engine.ready() {
            1
        } else if self.engine.ended() {
            2
        } else if self.engine.paused() {
            4
        } else {
            3
        };
        session.publish(state, self.engine.duration(), self.engine.position());
    }
    fn advance(&mut self) {
        if !self.engine.ready() || self.engine.failed() {
            return;
        }
        let Some(start) = self.pending.take() else {
            return;
        };
        if let Some(time) = start.seek {
            self.start_failed = self.engine.seek(time).is_err();
        }
        if start.play {
            self.started = self.engine.play(true).is_ok();
            self.start_failed |= !self.started;
        }
    }

    fn control(&mut self, command: &str, value: &str) -> Reply {
        if command == "fullscreen" {
            return if self.fullscreen(value == "1") {
                Reply::ready(Vec::new())
            } else {
                failed("No video surface is available for fullscreen")
            };
        }
        let result = match command {
            "play" | "pause" => {
                let play = command == "play";
                if let Some(start) = &mut self.pending {
                    start.play = play;
                    Ok(())
                } else {
                    if play && self.engine.ended() {
                        let _ = self.engine.seek(0.0);
                    }
                    let result = self.engine.play(play);
                    self.started |= play && result.is_ok();
                    result
                }
            }
            "seek" => {
                let Some(time) = milliseconds(value) else {
                    return failed("Invalid seek position");
                };
                if let Some(start) = &mut self.pending {
                    start.seek = Some(time);
                    Ok(())
                } else {
                    self.engine.seek(time)
                }
            }
            _ => {
                let Some(result) = self.engine.set(command, value) else {
                    return failed("Unknown media control or value");
                };
                result
            }
        };
        success(result)
    }

    fn status(&self) -> Reply {
        let state = if self.engine.failed() || self.start_failed {
            "failed"
        } else if !self.engine.ready() {
            "loading"
        } else if self.engine.ended() {
            "ended"
        } else if !self.engine.paused() {
            "playing"
        } else if self.started {
            "paused"
        } else {
            "ready"
        };
        Reply::ready(vec![
            state.into(),
            time_field(self.engine.position()).unwrap_or_else(|| "0".into()),
            time_field(self.engine.duration()).unwrap_or_default(),
            self.engine
                .buffered()
                .and_then(time_field)
                .unwrap_or_default(),
        ])
    }

    fn fullscreen(&mut self, enabled: bool) -> bool {
        self.surface
            .as_mut()
            .is_some_and(|surface| surface.fullscreen(enabled, &self.engine))
    }
}

pub(super) fn release_window(window: u64) {
    RUNTIME.with(|runtime| {
        if let Ok(mut runtime) = runtime.try_borrow_mut() {
            runtime.sessions.remove(&window);
            runtime.players.retain(|(owner, _), _| *owner != window);
        }
    });
}

pub(super) fn shutdown() {
    RUNTIME.with(|runtime| {
        let mut runtime = runtime.borrow_mut();
        runtime.sessions.clear();
        runtime.players.clear();
        runtime.foundation = None;
    });
}

pub(super) fn changed(window: u64) {
    RUNTIME.with(|runtime| {
        let Ok(mut runtime) = runtime.try_borrow_mut() else {
            return;
        };
        for (_, player) in runtime.players.range_mut((window, 0)..=(window, u64::MAX)) {
            player.advance();
            if let Some(surface) = &player.surface {
                surface.resize(&player.engine);
            }
        }
        runtime.publish(window);
    });
}

pub(super) fn transport_command(window: u64) {
    use session::Command;
    RUNTIME.with(|runtime| {
        let Ok(mut runtime) = runtime.try_borrow_mut() else {
            return;
        };
        let Runtime {
            sessions, players, ..
        } = &mut *runtime;
        let Some((id, session)) = sessions.get(&window) else {
            return;
        };
        let Some(player) = players.get_mut(&(window, *id)) else {
            return;
        };
        player.advance();
        for event in session.commands() {
            match event {
                Command::Play => {
                    player.control("play", "");
                }
                Command::Pause => {
                    player.control("pause", "");
                }
                Command::Stop => {
                    player.control("pause", "");
                    player.control("seek", "0");
                }
                Command::Seek(position) => {
                    if let Some(position) = time_field(position) {
                        player.control("seek", &position);
                    }
                }
                Command::Skip(delta) => {
                    let position = (player.engine.position() + delta).max(0.0);
                    if let Some(position) = time_field(position.min(player.engine.duration())) {
                        player.control("seek", &position);
                    }
                }
            }
        }
        player.publish(session);
    });
}

pub(super) fn tick() {
    RUNTIME.with(|runtime| {
        let Ok(mut runtime) = runtime.try_borrow_mut() else {
            return;
        };
        if runtime.sessions.is_empty()
            || runtime
                .last_publication
                .is_some_and(|time| time.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        runtime.last_publication = Some(Instant::now());
        for window in runtime.sessions.keys() {
            runtime.publish(*window);
        }
    });
}

pub(super) fn exit(window: u64, target: Handle) {
    RUNTIME.with(|runtime| {
        let Ok(mut runtime) = runtime.try_borrow_mut() else {
            return;
        };
        for (_, player) in runtime.players.range_mut((window, 0)..=(window, u64::MAX)) {
            if player
                .surface
                .as_ref()
                .is_some_and(|surface| surface.window == target)
            {
                player.fullscreen(false);
                break;
            }
        }
    });
}

#[cfg(feature = "video")]
pub(super) fn layout(window: u64, scale: f32, frames: &[(u64, Rect, Rect)]) {
    RUNTIME.with(|runtime| {
        let Ok(mut runtime) = runtime.try_borrow_mut() else {
            return;
        };
        for ((_, id), player) in runtime.players.range_mut((window, 0)..=(window, u64::MAX)) {
            if let Some(surface) = &mut player.surface {
                let projection = frames
                    .iter()
                    .find(|frame| frame.0 == *id)
                    .map(|&(_, frame, clip)| (pixels(frame, scale), pixels(clip, scale)));
                if projection != surface.inline {
                    surface.inline = projection;
                    if !surface.fullscreen {
                        surface.position_inline(&player.engine);
                    }
                }
            }
        }
    });
}

#[cfg(feature = "video")]
fn pixels(rect: Rect, scale: f32) -> WinRect {
    WinRect {
        left: (rect.x * scale).floor() as i32,
        top: (rect.y * scale).floor() as i32,
        right: ((rect.x + rect.width) * scale).ceil() as i32,
        bottom: ((rect.y + rect.height) * scale).ceil() as i32,
    }
}

struct Surface {
    window: Handle,
    owner: Handle,
    inline: Option<(WinRect, WinRect)>,
    fullscreen: bool,
}

impl Surface {
    fn new(owner: Handle) -> Option<Self> {
        unsafe {
            let module = GetModuleHandleW(null());
            let name = wide(CLASS);
            let definition = WndClass {
                size: std::mem::size_of::<WndClass>() as u32,
                style: 0,
                procedure: Some(surface_proc),
                class_extra: 0,
                window_extra: 0,
                module,
                large_icon: null_mut(),
                cursor: LoadCursorW(null_mut(), 32512_usize as *const u16),
                brush: null_mut(),
                menu: null(),
                name: name.as_ptr(),
                small_icon: null_mut(),
            };
            if RegisterClassExW(&definition) == 0 && GetLastError() != 1410 {
                return None;
            }
            let title = wide("Video");
            let window = CreateWindowExW(
                0,
                name.as_ptr(),
                title.as_ptr(),
                WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                owner,
                null_mut(),
                module,
                null_mut(),
            );
            if window.is_null() {
                return None;
            }
            SetWindowLongPtrW(window, USERDATA, owner as isize);
            Some(Self {
                window,
                owner,
                inline: None,
                fullscreen: false,
            })
        }
    }

    fn position_inline(&self, engine: &abi::Engine) {
        unsafe {
            let Some((frame, clip)) = self.inline else {
                ShowWindow(self.window, 0);
                return;
            };
            let rect = WinRect {
                left: frame.left.max(clip.left) - frame.left,
                top: frame.top.max(clip.top) - frame.top,
                right: frame.right.min(clip.right) - frame.left,
                bottom: frame.bottom.min(clip.bottom) - frame.top,
            };
            if rect.left >= rect.right || rect.top >= rect.bottom {
                ShowWindow(self.window, 0);
                return;
            }
            let width = frame.right - frame.left;
            let height = frame.bottom - frame.top;
            let region = CreateRectRgn(rect.left, rect.top, rect.right, rect.bottom);
            if region.is_null() || SetWindowRgn(self.window, region, 0) == 0 {
                if !region.is_null() {
                    DeleteObject(region);
                }
                ShowWindow(self.window, 0);
                return;
            }
            SetWindowPos(
                self.window,
                null_mut(),
                frame.left,
                frame.top,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
            );
            engine.resize(width, height);
        }
    }

    fn resize(&self, engine: &abi::Engine) {
        let mut rect = WinRect::default();
        if unsafe { GetClientRect(self.window, &mut rect) } != 0 {
            engine.resize(rect.right, rect.bottom);
        }
    }

    fn fullscreen(&mut self, value: bool, engine: &abi::Engine) -> bool {
        if self.fullscreen == value {
            return true;
        }
        unsafe {
            if value {
                let mut monitor: Monitor = std::mem::zeroed();
                monitor.size = std::mem::size_of::<Monitor>() as u32;
                let display = MonitorFromWindow(self.owner, MONITOR_DEFAULTTONEAREST);
                if GetMonitorInfoW(display, &mut monitor) == 0 {
                    return false;
                }
                let rect = monitor.screen;
                ShowWindow(self.window, 0);
                SetParent(self.window, null_mut());
                SetWindowLongPtrW(self.window, STYLE, WS_POPUP as isize);
                SetWindowLongPtrW(self.window, GWLP_HWNDPARENT, self.owner as isize);
                SetWindowRgn(self.window, null_mut(), 0);
                SetWindowPos(
                    self.window,
                    null_mut(),
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                );
                SetFocus(self.window);
                self.resize(engine);
            } else {
                ShowWindow(self.window, 0);
                SetWindowLongPtrW(self.window, STYLE, (WS_CHILD | WS_CLIPSIBLINGS) as isize);
                SetParent(self.window, self.owner);
                self.position_inline(engine);
                SetFocus(self.owner);
            }
        }
        self.fullscreen = value;
        true
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.window) };
    }
}

pub(super) fn contain(width: i32, height: i32, video_width: u32, video_height: u32) -> WinRect {
    let mut w = width;
    let mut h = height;
    if video_width > 0 && video_height > 0 {
        let scale =
            (f64::from(w) / f64::from(video_width)).min(f64::from(h) / f64::from(video_height));
        w = (f64::from(video_width) * scale).round() as i32;
        h = (f64::from(video_height) * scale).round() as i32;
    }
    let x = (width - w) / 2;
    let y = (height - h) / 2;
    WinRect {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

unsafe extern "system" fn surface_proc(
    window: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    unsafe {
        match message {
            WM_NCHITTEST if GetWindowLongPtrW(window, STYLE) as u32 & WS_CHILD != 0 => return -1,
            0x000f => {
                let mut state = std::mem::zeroed();
                let dc = BeginPaint(window, &mut state);
                FillRect(dc, &state.area, GetStockObject(4));
                EndPaint(window, &state);
                return 0;
            }
            0x0010 | 0x0203 => {
                PostMessageW(
                    GetWindowLongPtrW(window, USERDATA) as Handle,
                    EXIT_FULLSCREEN,
                    0,
                    window as isize,
                );
                return 0;
            }
            0x0100 if wparam == 27 => {
                PostMessageW(
                    GetWindowLongPtrW(window, USERDATA) as Handle,
                    EXIT_FULLSCREEN,
                    0,
                    window as isize,
                );
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}
