use alloc::{collections::BTreeMap, rc::Rc, string::String, vec::Vec};
use core::fmt;

use crate::{GestureEvent, Node, Point, PointerEvent, RichChange, RichCommand, Services};

#[derive(Default)]
pub struct Model(
    pub(crate) BTreeMap<String, String>,
    pub(crate) Rc<crate::hooks::Runtime>,
    pub(crate) Services,
    #[cfg(feature = "safe-area")] pub(crate) crate::runtime::safe_area::Measurements,
);

impl Clone for Model {
    fn clone(&self) -> Self {
        Self(
            self.0.clone(),
            Rc::default(),
            self.2.clone(),
            #[cfg(feature = "safe-area")]
            self.3.clone(),
        )
    }
}

impl fmt::Debug for Model {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Model").field(&self.0).finish()
    }
}

impl PartialEq for Model {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for Model {}

impl Model {
    /// Set the application bindings for this host or server request.
    pub fn with_services(mut self, services: Services) -> Self {
        self.2 = services;
        self
    }

    pub fn services(&self) -> &Services {
        &self.2
    }

    pub fn get(&self, key: &str) -> &str {
        let value = self.0.get(key).map(String::as_str).unwrap_or("");
        self.1.observe_model(key, value);
        value
    }

    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.0.insert(key.into(), value.into());
    }

    pub fn number(&self, key: &str) -> i64 {
        self.get(key).parse().unwrap_or(0)
    }

    /// Window placement published by the Windows host, including for reloadable scenes.
    pub fn window_placement(&self, window: u64) -> WindowPlacement {
        match self.get(&window_placement_key(window)) {
            "maximized" => WindowPlacement::Maximized,
            "fullscreen" => WindowPlacement::Fullscreen,
            _ => WindowPlacement::Restored,
        }
    }

    #[cfg(any(
        all(test, feature = "live"),
        all(feature = "desktop", target_os = "windows")
    ))]
    pub(crate) fn set_window_placement(&mut self, window: u64, placement: WindowPlacement) -> bool {
        let key = window_placement_key(window);
        let value = match placement {
            WindowPlacement::Restored => "",
            WindowPlacement::Maximized => "maximized",
            WindowPlacement::Fullscreen => "fullscreen",
        };
        if self.0.get(&key).map_or("", String::as_str) == value {
            return false;
        }
        if value.is_empty() {
            self.0.remove(&key);
        } else {
            self.set(key, value);
        }
        true
    }

    /// Prepare a view for a host that can commit it after mounting the nodes.
    /// A renderer that only emits HTML can call `Scene::view` directly.
    pub fn render(&self, scene: &(impl Scene + ?Sized), view: &View) -> Node {
        self.1.begin(view.window, false);
        scene.view(self, view)
    }

    /// Release hook state when a scene implements its own view teardown.
    pub fn unmount_view(&self, window: u64) {
        self.1.unmount(window);
    }
}

fn window_placement_key(window: u64) -> String {
    alloc::format!("ffcrate.window.{window}.placement")
}

/// Whether a window occupies its restored bounds, its work area, or the full display.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowPlacement {
    #[default]
    Restored,
    Maximized,
    Fullscreen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Press,
    LongPress,
    PanStart,
    PanMove,
    PanEnd,
    Pinch,
    Cancel,
    Change,
    Submit,
    ItemPress,
    Selection,
    MenuSelect,
    TaskSucceeded,
    TaskFailed,
    WorkerEvent,
    FilesSelected,
    WorkletStarted,
    WorkletProgress,
    WorkletSucceeded,
    WorkletFailed,
    WorkletCancelled,
    WorkletStopped,
    Gesture,
    Pointer,
    DeepLink,
    ScrollEnd,
    ScrollViewport,
    /// A control-specific navigation key, named as in DOM KeyboardEvent.key.
    Key,
    FilesCancelled,
    AnimationEnd,
    ToastTimeout,
    Notification,
    /// A confirmed swap or move within a sortable collection.
    Reorder,
    /// A validated string from the main frame of an embedded page.
    WebMessage,
    /// Completion of a typed system or media request.
    System,
}

impl AsRef<[Self]> for ActionKind {
    fn as_ref(&self) -> &[Self] {
        core::slice::from_ref(self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub target: u64,
    pub id: u64,
    pub kind: ActionKind,
    pub window: u64,
    pub route: String,
    pub position: Point,
    /// Visible bounds of the activated view, in window coordinates when available.
    pub target_bounds: Option<crate::Rect>,
    pub delta: Point,
    pub scale: f32,
    pub value: String,
    pub item: Option<u64>,
    pub rich: Option<RichChange>,
    pub files: Vec<String>,
    pub gesture: Option<GestureEvent>,
    pub pointer: Option<PointerEvent>,
}

impl Action {
    pub fn system_reply(&self) -> Option<crate::system::Reply> {
        (self.kind == ActionKind::System).then_some(())?;
        crate::system::Reply::decode(&self.value)
    }

    pub fn notification_event(&self) -> Option<crate::notifications::NotificationEvent> {
        (self.kind == ActionKind::Notification).then_some(())?;
        crate::notifications::NotificationEvent::decode(&self.value)
    }

    /// Creates an action with default event data. Hosts can attach window and input context.
    pub fn new(target: u64, id: u64, kind: ActionKind) -> Self {
        Self {
            target,
            id,
            kind,
            window: 0,
            route: String::new(),
            position: Point::default(),
            target_bounds: None,
            delta: Point::default(),
            scale: 1.0,
            value: String::new(),
            item: None,
            rich: None,
            files: Vec::new(),
            gesture: None,
            pointer: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowSpec {
    pub title: String,
    pub route: String,
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
    pub custom_chrome: bool,
    pub fullscreen_on_maximize: bool,
}

impl WindowSpec {
    pub fn new(
        title: impl Into<String>,
        route: impl Into<String>,
        width: u32,
        height: u32,
    ) -> Self {
        Self {
            title: title.into(),
            route: route.into(),
            width,
            height,
            fullscreen: false,
            custom_chrome: false,
            fullscreen_on_maximize: false,
        }
    }

    pub fn fullscreen(mut self, enabled: bool) -> Self {
        self.fullscreen = enabled;
        self
    }

    pub fn custom_chrome(mut self, enabled: bool) -> Self {
        self.custom_chrome = enabled;
        self
    }

    /// Make the Windows maximize control toggle a borderless window sized to the monitor.
    pub fn fullscreen_on_maximize(mut self, enabled: bool) -> Self {
        self.fullscreen_on_maximize = enabled;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum WindowCommand {
    Open(WindowSpec),
    Show(WindowSpec),
    Close(u64),
    ToggleFullscreen(u64),
    ToggleMaximized(u64),
    Minimize(u64),
    ToggleMenuBarExtra,
    Quit,
    RunTask(u64),
    RunTaskWith {
        task: u64,
        input: Vec<String>,
    },
    Worklet(WorkletCommand),
    CopyText(String),
    #[cfg(debug_assertions)]
    DebugDiagnostic(crate::devtools::diagnostics::Report),
    Notification(crate::notifications::Request),
    System(crate::system::Request),
    /// Open a browser from a user action. HTTPS and localhost HTTP are supported.
    OpenBrowser(String),
    ChooseFiles {
        action: u64,
        dialog: FileDialog,
    },
    /// Open the Windows folder picker. The callback receives FilesSelected,
    /// FilesCancelled or TaskFailed.
    ChooseDirectory {
        action: u64,
        title: String,
        initial_directory: Option<String>,
    },
    /// Release a browser object URL once the app has discarded the selected file.
    ReleaseFile(String),
    ChoosePhotos {
        action: u64,
        picker: PhotoPicker,
    },
    /// Publish already-written sandbox files through the system document picker.
    /// Mobile save dialogs return a staging path. Report the export through
    /// FilesSelected or TaskFailed, using the supplied action ID.
    ExportDocuments {
        action: u64,
        paths: Vec<String>,
    },
    Edit {
        window: u64,
        target: u64,
        command: RichCommand,
    },
    FocusWidget {
        window: u64,
        target: u64,
        select_all: bool,
    },
}

impl From<crate::system::Request> for WindowCommand {
    fn from(request: crate::system::Request) -> Self {
        Self::System(request)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkletCommand {
    Spawn {
        lane: u64,
        program: u64,
        name: String,
    },
    Run {
        lane: u64,
        input: String,
    },
    Cancel(u64),
    Stop(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDialog {
    pub title: String,
    pub extensions: Vec<String>,
    pub multiple: bool,
    pub save_name: Option<String>,
}

impl FileDialog {
    pub fn open(title: impl Into<String>, extensions: &[&str]) -> Self {
        Self {
            title: title.into(),
            extensions: extensions.iter().map(|value| (*value).into()).collect(),
            multiple: false,
            save_name: None,
        }
    }

    pub fn multiple(mut self, enabled: bool) -> Self {
        self.multiple = enabled;
        self
    }

    pub fn save(mut self, suggested_name: impl Into<String>) -> Self {
        self.save_name = Some(suggested_name.into());
        self.multiple = false;
        self
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PhotoKind {
    Images,
    Videos,
    ImagesAndVideos,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PhotoPicker {
    pub title: String,
    pub kind: PhotoKind,
    pub limit: u32,
}

impl PhotoPicker {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            kind: PhotoKind::Images,
            limit: 1,
        }
    }

    pub fn kind(mut self, kind: PhotoKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn limit(mut self, limit: u32) -> Self {
        self.limit = limit.clamp(1, 100);
        self
    }

    /// A file chooser fallback for hosts without a system photo library picker.
    pub fn file_dialog(&self) -> FileDialog {
        let mut extensions = Vec::new();
        if self.kind != PhotoKind::Videos {
            extensions.extend([
                "jpg", "jpeg", "png", "gif", "heic", "heif", "webp", "avif", "tiff", "bmp",
            ]);
        }
        if self.kind != PhotoKind::Images {
            extensions.extend(["mov", "mp4", "m4v", "webm", "avi", "mkv"]);
        }
        FileDialog::open(&self.title, &extensions).multiple(self.limit > 1)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub window: u64,
    pub route: String,
}

/// Native logic and view builder. Stable widget keys belong in the view.
/// Store app data in Model when a development build uses a reloadable scene.
pub trait Scene {
    fn view(&self, model: &Model, view: &View) -> Node;

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>);

    fn refresh(&mut self, _model: &Model, _views: &[View]) -> bool {
        false
    }

    /// Consume the latest diagnostic outcome of a development reload.
    #[cfg(debug_assertions)]
    fn take_refresh_status(&mut self) -> Option<crate::devtools::diagnostics::RefreshStatus> {
        None
    }

    /// Describe the scene source used by the debug host.
    #[cfg(debug_assertions)]
    fn refresh_info(&self) -> Option<crate::devtools::diagnostics::RefreshInfo<'_>> {
        None
    }

    /// Consume a pending external-store update on the host thread.
    fn take_invalidation(&self, model: &Model, window: u64) -> bool {
        model.1.take_invalidation(window)
    }

    /// Flush effects after this view becomes visible.
    fn commit(&self, model: &Model, view: &View, commands: &mut Vec<WindowCommand>) {
        model.1.commit(view.window, commands);
    }

    /// Dispose effects and runtime values when the host releases a view.
    fn unmount(&self, model: &Model, view: &View) {
        model.unmount_view(view.window);
    }
}
