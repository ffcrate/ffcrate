//! Native window hosting, event dispatch and rendering.

use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    ffi::c_void,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

#[cfg(all(
    feature = "webview",
    any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android",
        all(windows, feature = "webview2")
    )
))]
mod webview;

use crate::{
    Action, ActionKind, DeepLinks, Event, FileDialog, InlineImage, Key, Model, Modifiers,
    PhotoPicker, Point, PointerEvent, PointerPhase, RichDocument, Scene, Size, Ui, UiResponse,
    View, WindowCommand, WindowControl, WindowSpec,
};

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android", windows))]
mod accessibility;
#[cfg(all(debug_assertions, feature = "agent"))]
mod agent;
#[cfg(any(
    target_os = "macos",
    target_os = "windows",
    target_os = "ios",
    target_os = "android"
))]
mod blur;
mod clipboard;
mod dispatch;
mod session;
mod surface;
#[cfg(any(target_os = "windows", target_os = "ios", target_os = "android"))]
use dispatch::ffcrate_host_event;
#[cfg(any(target_os = "ios", target_os = "android"))]
use dispatch::{apply_effects, document_result};
#[cfg(target_os = "windows")]
use surface::{ffcrate_host_canvas_color, ffcrate_host_paint, host_cursor, host_window_hit};
#[cfg(all(
    feature = "transfer",
    any(
        target_os = "macos",
        target_os = "windows",
        target_os = "ios",
        target_os = "android"
    )
))]
mod background_transfer;
#[cfg(debug_assertions)]
mod developer;
#[cfg(debug_assertions)]
mod diagnostics;
mod jobs;
mod notifications;
#[cfg(debug_assertions)]
mod profile;
mod system;
mod worklets;
use clipboard::ClipboardAssets;
pub use jobs::Worker;
use jobs::{Jobs, Task};
use worklets::{Program, Worklets};
pub use worklets::{SharedValue, WorkletContext};

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod native;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod native;
#[cfg(any(target_os = "ios", target_os = "android"))]
#[path = "mobile.rs"]
mod native;
#[cfg(not(any(
    target_os = "macos",
    target_os = "windows",
    target_os = "ios",
    target_os = "android"
)))]
#[path = "unsupported.rs"]
mod native;

#[cfg(any(target_os = "ios", target_os = "android"))]
pub use native::background;
#[cfg(target_os = "android")]
pub use native::register_android;
#[cfg(all(target_os = "android", feature = "ota"))]
pub(crate) fn mobile_cache_dir() -> PathBuf {
    native::cache_dir()
}
#[cfg(all(feature = "mobile", any(target_os = "ios", target_os = "android")))]
pub use native::{paths as mobile_paths, rasterize_square};

/// Registers a TrueType or OpenType font for the process. Use its family or
/// PostScript name in Node::font.
pub fn register_font(path: impl AsRef<Path>) -> Result<(), String> {
    native::register_font(path.as_ref())
}

/// Measure a view using the desktop host's font metrics, in logical pixels.
pub fn measure_content_height(window: u64, node: &crate::Node, width: f32) -> Option<f32> {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    return native::measure_content_height(window, node, width);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (window, node, width);
        None
    }
}

/// Open a local file with its system-associated application on macOS or Windows.
pub fn open_file(path: impl AsRef<Path>) -> Result<(), String> {
    let path = path.as_ref();
    if !path.is_absolute() || !path.is_file() {
        return Err("Expected an existing absolute file path".into());
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    return native::open_file(path);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    Err("Opening a local file is unavailable on this platform".into())
}

/// Assign the Dock icon from the main thread before starting the macOS host.
#[cfg(target_os = "macos")]
pub fn set_application_icon(path: impl AsRef<Path>) -> bool {
    native::set_application_icon(path.as_ref())
}

/// Read the native fullscreen state from a desktop scene action on the UI thread.
pub fn is_fullscreen(window: u64) -> bool {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    return native::is_fullscreen(window);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = window;
        false
    }
}

/// Read the native maximized state for a Windows caption control.
#[cfg(target_os = "windows")]
pub fn is_maximized(window: u64) -> bool {
    native::is_maximized(window)
}

#[cfg(target_os = "windows")]
const WINDOW_PLACEMENT_CHANGED: u32 = 22;

/// Register a portable Windows executable for this user. MSIX registers its manifest extension.
#[cfg(target_os = "windows")]
pub fn register_deep_link(links: &DeepLinks, executable: impl AsRef<Path>) -> Result<(), String> {
    native::register_deep_link(links, executable.as_ref())
}

/// Create the per-user Windows Start menu shortcut used by protocol-based
/// notification activation. Register the application's URL scheme separately.
#[cfg(target_os = "windows")]
pub fn register_notifications(
    app_user_model_id: &str,
    name: &str,
    executable: impl AsRef<Path>,
) -> Result<(), String> {
    notifications::register_shortcut(app_user_model_id, name, executable.as_ref())
}

pub struct Application<S> {
    scene: S,
    model: Model,
    extra: Option<MenuBarExtra>,
    workers: Vec<Worker>,
    tasks: BTreeMap<u64, Task>,
    programs: BTreeMap<u64, Program>,
    links: Option<DeepLinks>,
    #[cfg(all(windows, feature = "share-inbox"))]
    share_target: Option<(String, String)>,
    notification_identity: Option<String>,
    #[cfg(feature = "release-diagnostics")]
    release_diagnostics: Option<crate::release_diagnostics::Recorder>,
    #[cfg(debug_assertions)]
    devtools: Option<crate::devtools::ThreadMonitor>,
    #[cfg(all(debug_assertions, feature = "agent"))]
    agent: Option<agent::Endpoint>,
}

/// A native status item with an FFCrate-rendered popover on macOS and Windows.
/// Configure one to keep the application and its workers active after the last window closes.
#[derive(Clone, Debug)]
pub struct MenuBarExtra {
    pub title: String,
    pub icon: Option<PathBuf>,
    pub content: WindowSpec,
}

impl MenuBarExtra {
    pub fn new(title: impl Into<String>, content: WindowSpec) -> Self {
        Self {
            title: title.into(),
            icon: None,
            content,
        }
    }

    /// An image readable by AppKit on macOS, or an ICO file on Windows.
    pub fn icon(mut self, path: impl Into<PathBuf>) -> Self {
        self.icon = Some(path.into());
        self
    }
}

impl<S: Scene + 'static> Application<S> {
    pub fn new(scene: S) -> Self {
        Self {
            scene,
            model: Model::default(),
            extra: None,
            workers: Vec::new(),
            tasks: BTreeMap::new(),
            programs: BTreeMap::new(),
            links: None,
            #[cfg(all(windows, feature = "share-inbox"))]
            share_target: None,
            notification_identity: None,
            #[cfg(feature = "release-diagnostics")]
            release_diagnostics: None,
            #[cfg(debug_assertions)]
            devtools: None,
            #[cfg(all(debug_assertions, feature = "agent"))]
            agent: None,
        }
    }

    pub fn model(mut self, model: Model) -> Self {
        self.model = model;
        self
    }

    /// Enable the local debug inspector and performance overlay.
    /// Press F12 on desktop or dispatch `devtools::TOGGLE_DEV_MENU` to open the developer menu.
    #[cfg(debug_assertions)]
    pub fn devtools(self) -> Self {
        self.devtools_with_monitor(crate::devtools::ThreadMonitor::default())
    }

    /// Include any additional threads registered with this monitor in DevTools.
    #[cfg(debug_assertions)]
    pub fn devtools_with_monitor(mut self, monitor: crate::devtools::ThreadMonitor) -> Self {
        self.devtools = Some(monitor);
        self
    }

    /// Expose this debug application to the local FFCrate agent CLI.
    /// The endpoint contains a loopback port and the session token from the launcher.
    #[cfg(all(debug_assertions, feature = "agent"))]
    pub fn agent(mut self, endpoint: &str) -> Result<Self, String> {
        self.agent = Some(agent::Endpoint::parse(endpoint)?);
        self.devtools.get_or_insert_with(Default::default);
        Ok(self)
    }

    /// Activate the debug bridge when the CLI supplied a session at startup.
    #[cfg(all(debug_assertions, feature = "agent"))]
    pub fn agent_from_launcher(self) -> Result<Self, String> {
        #[cfg(target_os = "android")]
        let endpoint = {
            let path = native::cache_dir().join("ffcrate-agent");
            match std::fs::read_to_string(&path) {
                Ok(text) => {
                    std::fs::remove_file(path).map_err(|error| error.to_string())?;
                    Some(text)
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => return Err(error.to_string()),
            }
        };
        #[cfg(not(target_os = "android"))]
        let endpoint = std::env::var("FFCRATE_AGENT_ENDPOINT").ok();
        match endpoint {
            Some(endpoint) => self.agent(&endpoint),
            None => Ok(self),
        }
    }

    pub fn menu_bar_extra(mut self, extra: MenuBarExtra) -> Self {
        self.extra = Some(extra);
        self
    }

    /// Accept a declared URL scheme and deliver validated links to the scene.
    pub fn deep_links(mut self, links: DeepLinks) -> Self {
        self.links = Some(links);
        self
    }

    /// Accept Windows Share Sheet activations declared in this app's MSIX manifest.
    /// The namespace identifies the share inbox and the route uses the app's deep-link scheme.
    #[cfg(all(windows, feature = "share-inbox"))]
    pub fn windows_share_target(
        mut self,
        namespace: impl Into<String>,
        route: impl Into<String>,
    ) -> Self {
        self.share_target = Some((namespace.into(), route.into()));
        self
    }

    /// Record window changes and selected action IDs in a private release journal.
    #[cfg(feature = "release-diagnostics")]
    pub fn release_diagnostics(
        mut self,
        journal: crate::release_diagnostics::Journal,
    ) -> std::io::Result<Self> {
        self.release_diagnostics = Some(crate::release_diagnostics::Recorder::start(journal)?);
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            unsafe extern "C" {
                fn ff_start_exit_diagnostics();
            }
            unsafe {
                ff_start_exit_diagnostics();
            }
        }
        Ok(self)
    }

    /// Use a registered Windows Start menu AppUserModelID for an unpackaged app.
    /// Packaged Windows applications and other hosts discover their own identity.
    pub fn notification_identity(mut self, app_user_model_id: impl Into<String>) -> Self {
        self.notification_identity = Some(app_user_model_id.into());
        self
    }

    pub fn worker(mut self, worker: Worker) -> Self {
        self.workers.push(worker);
        self
    }

    /// Invoked off the UI thread when the scene emits `WindowCommand::RunTask`.
    pub fn task(
        mut self,
        id: u64,
        run: impl Fn() -> Result<String, String> + Send + Sync + 'static,
    ) -> Self {
        self.tasks.insert(id, Arc::new(move |_| run()));
        self
    }

    pub fn task_with(
        mut self,
        id: u64,
        run: impl Fn(Vec<String>) -> Result<String, String> + Send + Sync + 'static,
    ) -> Self {
        self.tasks.insert(id, Arc::new(run));
        self
    }

    /// Registers a Rust handler owned by the native host. Components create and manage its threads.
    pub fn worklet(
        mut self,
        id: u64,
        run: impl Fn(WorkletContext, String) -> Result<String, String> + Send + Sync + 'static,
    ) -> Self {
        self.programs.insert(id, Arc::new(run));
        self
    }

    /// Runs the native event loop. Call from the main thread.
    pub fn run(self, first: WindowSpec) -> Result<(), String> {
        self.run_native(Some(first.clone()), Some(first))
    }

    /// Run the same executable as a tray application without an initial window.
    pub fn run_background(self) -> Result<(), String> {
        self.run_background_at(None)
    }

    /// Run in the tray and open this window on app reactivation or a deep link.
    pub fn run_background_with_home(self, home: WindowSpec) -> Result<(), String> {
        self.run_background_at(Some(home))
    }

    fn run_background_at(self, home: Option<WindowSpec>) -> Result<(), String> {
        if self.extra.is_none() {
            return Err("background mode requires a menu bar extra".into());
        }
        self.run_native(None, home)
    }

    fn run_native(self, first: Option<WindowSpec>, home: Option<WindowSpec>) -> Result<(), String> {
        let extra = self.extra.clone();
        let links = self.links.clone();
        #[cfg(all(windows, feature = "share-inbox"))]
        let share_link = if let Some((namespace, route)) = &self.share_target {
            ffcrate_share::ShareTarget::new(namespace)
                .ok_or("Invalid Windows share inbox namespace")?;
            let link = links
                .as_ref()
                .and_then(|links| links.url(route))
                .ok_or("The Windows share target requires an application deep link")?;
            native::receive_share(namespace)?.then_some(link)
        } else {
            None
        };
        let mut session = self.session(home)?;
        let first = first.as_ref().map(|spec| (session.add(spec), spec));
        let monitor_frames = session.monitors_frames();
        let host = RefCell::new(session);
        let context = (&host as *const RefCell<Session>)
            .cast_mut()
            .cast::<c_void>();
        native::run(
            context,
            first,
            extra.as_ref(),
            links.as_ref(),
            monitor_frames,
            #[cfg(all(windows, feature = "share-inbox"))]
            share_link,
        )
    }

    fn session(self, home: Option<WindowSpec>) -> Result<Session, String> {
        #[cfg(feature = "cache")]
        initialize_images();
        #[cfg(debug_assertions)]
        let profile = self.devtools.map(profile::Profile::new);
        #[cfg(debug_assertions)]
        let threads = profile.as_ref().map(|profile| profile.threads.clone());
        let worklets = Worklets::new(self.programs);
        #[cfg(debug_assertions)]
        let worklets = worklets.profile(threads.clone());
        Ok(Session {
            scene: Box::new(self.scene),
            model: self.model,
            windows: BTreeMap::new(),
            next_window: 1,
            started: Instant::now(),
            pending_refresh: false,
            clipboard: None,
            clipboard_assets: ClipboardAssets::default(),
            home,
            extra: self.extra,
            extra_window: None,
            jobs: Jobs::new(
                self.tasks,
                self.workers,
                #[cfg(debug_assertions)]
                threads,
            )?,
            worklets,
            links: self.links,
            notification_identity: self.notification_identity,
            #[cfg(feature = "release-diagnostics")]
            release_diagnostics: self.release_diagnostics,
            incoming_links: VecDeque::new(),
            #[cfg(feature = "cache")]
            images_revision: crate::assets::images::revision(),
            #[cfg(debug_assertions)]
            profile,
            #[cfg(all(debug_assertions, feature = "agent"))]
            agent: self.agent.map(agent::Bridge::start).transpose()?,
        })
    }

    /// Attach to the Activity's main thread and retain the scene until onDestroy.
    #[cfg(target_os = "android")]
    pub fn attach_android(self, first: WindowSpec) -> Result<AndroidSession, String> {
        let fullscreen = first.fullscreen;
        let mut session = self.session(Some(first.clone()))?;
        let first = session.add(&first);
        Ok(AndroidSession {
            host: RefCell::new(session),
            first,
            fullscreen,
        })
    }

    /// Mount a scene in a UIKit view controller already owned by the application.
    ///
    /// # Safety
    /// Call on the main thread with a valid, retained UIViewController pointer.
    /// Keep the attachment on that thread and drop it before releasing the parent.
    #[cfg(target_os = "ios")]
    pub unsafe fn attach_ios(
        self,
        parent: *mut c_void,
        first: WindowSpec,
    ) -> Result<IosAttachment, String> {
        let mut session = self.session(Some(first.clone()))?;
        let id = session.add(&first);
        let host = Box::new(RefCell::new(session));
        let context = (&*host as *const RefCell<Session>).cast_mut().cast();
        if !unsafe { ff_mobile_embed(context, id, parent, first.fullscreen) } {
            return Err("UIKit could not attach the FFCrate scene".into());
        }
        Ok(IosAttachment { host, first: id })
    }
}

#[cfg(target_os = "ios")]
unsafe extern "C" {
    fn ff_mobile_embed(
        context: *mut c_void,
        id: u64,
        parent: *mut c_void,
        fullscreen: bool,
    ) -> bool;
    fn ff_mobile_detach(context: *mut c_void);
}

#[cfg(target_os = "ios")]
pub struct IosAttachment {
    host: Box<RefCell<Session>>,
    first: u64,
}

#[cfg(target_os = "ios")]
impl IosAttachment {
    /// Forward a system URL from the enclosing application's scene delegate.
    pub fn open_url(&self, url: &str) {
        let context = (&*self.host as *const RefCell<Session>).cast_mut().cast();
        let event = NativeEvent {
            kind: 18,
            ..NativeEvent::default()
        };
        unsafe { ffcrate_host_event(context, self.first, event, url.as_ptr(), url.len()) };
    }
}

#[cfg(target_os = "ios")]
impl Drop for IosAttachment {
    fn drop(&mut self) {
        let context = (&*self.host as *const RefCell<Session>).cast_mut().cast();
        unsafe { ff_mobile_detach(context) };
        let host = self.host.get_mut();
        for (window, view) in core::mem::take(&mut host.windows) {
            system::close(window);
            host.worklets.close_window(window);
            host.scene.unmount(&host.model, &view.view);
        }
    }
}

#[cfg(target_os = "android")]
pub struct AndroidSession {
    host: RefCell<Session>,
    first: u64,
    fullscreen: bool,
}

#[cfg(target_os = "android")]
impl Drop for AndroidSession {
    fn drop(&mut self) {
        let host = self.host.get_mut();
        for (id, window) in core::mem::take(&mut host.windows) {
            host.worklets.close_window(id);
            host.scene.unmount(&host.model, &window.view);
        }
    }
}

struct Window {
    view: View,
    root: crate::Node,
    ui: Ui,
    presented: bool,
    commit_ready: bool,
    focus_after_paint: Option<(u64, bool)>,
    focus_redraw: bool,
    redraw_on_tick: bool,
    layout_scale: f32,
    #[cfg(debug_assertions)]
    inspection_pending: Option<(f64, f64)>,
    #[cfg(debug_assertions)]
    performance: profile::Overlay,
    #[cfg(debug_assertions)]
    developer: developer::Layer,
    #[cfg(debug_assertions)]
    diagnostics: diagnostics::Surface,
}

impl Window {
    fn accessibility_ui(&self) -> &Ui {
        #[cfg(debug_assertions)]
        if self.developer.modal_ui() {
            return self.developer.ui();
        }
        &self.ui
    }

    fn accessibility_ui_mut(&mut self) -> &mut Ui {
        #[cfg(debug_assertions)]
        if self.developer.modal_ui() {
            return self.developer.ui_mut();
        }
        &mut self.ui
    }
}

/// Per-paint measurements from the same native window as the drawing target.
#[cfg(any(
    target_os = "macos",
    target_os = "windows",
    target_os = "ios",
    target_os = "android"
))]
#[repr(C)]
pub(super) struct NativeViewport {
    scale: f32,
    screen_width: f32,
    screen_height: f32,
    top: f32,
    right: f32,
    bottom: f32,
    left: f32,
    rotation: i32,
    system_top: f32,
    system_right: f32,
    system_bottom: f32,
    system_left: f32,
    visible_width: f32,
    visible_height: f32,
    keyboard_inset: f32,
}

struct Session {
    scene: Box<dyn Scene>,
    model: Model,
    windows: BTreeMap<u64, Window>,
    next_window: u64,
    started: Instant,
    pending_refresh: bool,
    clipboard: Option<(u64, RichDocument)>,
    clipboard_assets: ClipboardAssets,
    home: Option<WindowSpec>,
    extra: Option<MenuBarExtra>,
    extra_window: Option<u64>,
    jobs: Jobs,
    worklets: Worklets,
    links: Option<DeepLinks>,
    incoming_links: VecDeque<String>,
    notification_identity: Option<String>,
    #[cfg(feature = "release-diagnostics")]
    release_diagnostics: Option<crate::release_diagnostics::Recorder>,
    #[cfg(feature = "cache")]
    images_revision: u64,
    #[cfg(debug_assertions)]
    profile: Option<profile::Profile>,
    #[cfg(all(debug_assertions, feature = "agent"))]
    agent: Option<agent::Bridge>,
}

#[cfg(feature = "release-diagnostics")]
impl Drop for Session {
    fn drop(&mut self) {
        if !std::thread::panicking()
            && let Some(recorder) = self.release_diagnostics.take()
        {
            let _ = recorder.finish();
        }
    }
}

enum Effect {
    Open(u64, WindowSpec),
    ShowExtra(u64, WindowSpec),
    Focus(u64),
    Close(u64),
    ToggleFullscreen(u64),
    ToggleMaximized(u64),
    Minimize(u64),
    Quit,
    Invalidate(u64),
    #[cfg(all(
        debug_assertions,
        feature = "agent",
        any(target_os = "ios", target_os = "android")
    ))]
    AgentKeyboard(u64, bool),
    #[cfg(all(debug_assertions, feature = "agent"))]
    AgentSnapshot(u64, crate::system::Request),
    Clipboard(String, Option<RichDocument>),
    #[cfg(debug_assertions)]
    CopyTrace {
        text: String,
        saved_path: Option<std::path::PathBuf>,
    },
    Paste(u64, bool),
    ChooseFiles(u64, u64, FileDialog),
    ChooseDirectory {
        window: u64,
        action: u64,
        title: String,
        initial_directory: Option<String>,
    },
    ChoosePhotos(u64, u64, PhotoPicker),
    ExportDocuments(u64, u64, Vec<String>),
    OpenBrowser(String),
    Notification(u64, crate::notifications::Request),
    System(u64, crate::system::Request),
}

#[cfg(feature = "cache")]
fn initialize_images() {
    use crate::assets::images;
    if images::active().is_some() {
        return;
    }
    #[cfg(target_os = "android")]
    let directory = native::cache_dir().join("ffcrate-assets");
    #[cfg(target_os = "ios")]
    let directory = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Library/Caches/ffcrate-assets");
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    let directory = {
        let Ok(executable) = std::env::current_exe() else {
            return;
        };
        let Some(name) = executable.file_stem().and_then(|name| name.to_str()) else {
            return;
        };
        let name: String = name
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || "-_".contains(character) {
                    character
                } else {
                    '-'
                }
            })
            .collect();
        let Ok(paths) = crate::files::Paths::desktop(&name) else {
            return;
        };
        paths.cache.path().join("assets")
    };
    if let Err(error) = images::configure(images::Settings::new(directory))
        && error.kind() != std::io::ErrorKind::AlreadyExists
    {
        eprintln!("FFCrate image cache: {error}");
    }
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct NativeEvent {
    kind: u32,
    code: u32,
    flags: u32,
    x: f32,
    y: f32,
    a: f32,
    b: f32,
}
