//! Windowed WebView2 surfaces hosted next to the Win32 Canvas renderer.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
    ffi::c_void,
    hash::{DefaultHasher, Hash, Hasher},
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    ptr::{null, null_mut},
    rc::{Rc, Weak},
};

use super::{
    CreateWindowExW, DeleteObject, DestroyWindow, GetClientRect, GetModuleHandleW, Handle,
    InvalidateRect, PostMessageW, SetWindowPos, ShowWindow, WinRect, handle, wide,
};
use crate::{
    Node, Rect, Ui,
    webview::{MAX_MESSAGE, Origin, WebCommand, WebView, evergreen},
};

#[path = "windows_webview2/com.rs"]
mod com;
use com::{Com, Guid, HResult, Raw, handler};

pub(super) const MESSAGE: u32 = 0x805a;

// Interface IDs and slots follow the published WebView2.idl. The wrapper keeps
// SDK structs out of the Scene ABI, including in debug scene replacement.
const ENV_COMPLETED: Guid = Guid::new(0x4e8a3389_c9d8_4bd2_b6b5_124fee6cc14d);
const ENVIRONMENT_10: Guid = Guid::new(0xee0eb9df_6f12_46ce_b53f_3f47b9c928e0);
const CONTROLLER_COMPLETED: Guid = Guid::new(0x6c4819f3_c9b7_4260_8127_c9f5bde7f68c);
const SCRIPT_COMPLETED: Guid = Guid::new(0xb99369f3_9b11_47b5_bc6f_8e7895fcea17);
const NAVIGATION_STARTING: Guid = Guid::new(0x9adbe429_f36d_432b_9ddc_f8881fbd76e3);
const MESSAGE_RECEIVED: Guid = Guid::new(0x57213f19_00e6_49fa_8e07_898ea01ecbd2);
const NEW_WINDOW: Guid = Guid::new(0xd4c185fe_c81c_4989_97af_2d3fa7ab5651);
const PERMISSION_REQUESTED: Guid = Guid::new(0x15e1c6a3_c72a_4df3_91d7_d097fbec6bfd);
const WEB_VIEW_4: Guid = Guid::new(0x20d02d59_6df2_42dc_bd06_f98a694b1302);
const DOWNLOAD_STARTING: Guid = Guid::new(0xefedc989_c396_41ca_83f7_07f845a55724);
const FULLSCREEN_CHANGED: Guid = Guid::new(0xe45d98b1_afef_45be_8baf_6c7728867f73);
const PROCESS_FAILED: Guid = Guid::new(0x79e0aea4_990b_42d9_aa1d_0fcc2e5bc7f1);

// Match the message API exposed by our other native hosts. WebView2 only
// reports messages from the main document through this interface.
const MESSAGE_BRIDGE: &str = r#"if (window === window.top) {
  window.addEventListener("message", (event) => {
    if (event.source === window && event.origin === location.origin) {
      window.chrome.webview.postMessage(event.data);
    }
  });
}"#;

type CreateEnvironment = unsafe extern "system" fn(*const u16, *const u16, Raw, Raw) -> HResult;

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: Raw, mode: u32) -> HResult;
    fn CoUninitialize();
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> Handle;
    fn CreateRoundRectRgn(
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        ellipse_width: i32,
        ellipse_height: i32,
    ) -> Handle;
    fn CombineRgn(destination: Handle, first: Handle, second: Handle, mode: i32) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowRgn(window: Handle, region: Handle, redraw: i32) -> i32;
}

#[cfg(target_env = "msvc")]
unsafe extern "system" {
    fn CreateCoreWebView2EnvironmentWithOptions(
        browser: *const u16,
        data: *const u16,
        options: Raw,
        completed: Raw,
    ) -> HResult;
}

#[cfg(target_env = "msvc")]
fn loader() -> Option<CreateEnvironment> {
    Some(CreateCoreWebView2EnvironmentWithOptions)
}

#[cfg(not(target_env = "msvc"))]
fn loader() -> Option<CreateEnvironment> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(path: *const u16, file: Handle, flags: u32) -> Handle;
        fn GetProcAddress(module: Handle, name: *const u8) -> Raw;
    }
    static CREATE: std::sync::OnceLock<Option<CreateEnvironment>> = std::sync::OnceLock::new();
    *CREATE.get_or_init(|| {
        let dll = std::env::current_exe()
            .ok()?
            .with_file_name("WebView2Loader.dll");
        let dll: Vec<_> = dll.as_os_str().encode_wide().chain([0]).collect();
        // Only load the loader beside the executable and its system prerequisites.
        // Retain the DLL for the process lifetime because COM completion is async.
        let module = unsafe { LoadLibraryExW(dll.as_ptr(), null_mut(), 0x100 | 0x800) };
        if module.is_null() {
            return None;
        }
        let initialize = unsafe {
            GetProcAddress(
                module,
                c"CreateCoreWebView2EnvironmentWithOptions".as_ptr().cast(),
            )
        };
        (!initialize.is_null())
            .then(|| unsafe { std::mem::transmute::<Raw, CreateEnvironment>(initialize) })
    })
}

pub(super) struct Apartment(bool);

impl Apartment {
    pub(super) fn new() -> Self {
        let Some(create) = evergreen::installed().then(loader).flatten() else {
            return Self(false);
        };
        let Some((private_data, applications)) = data_folders() else {
            return Self(false);
        };
        if unsafe { CoInitializeEx(null_mut(), 2) } < 0 {
            return Self(false);
        }
        STATE.with_borrow_mut(|state| {
            *state = Some(State {
                create,
                private_data,
                applications,
                pending: BTreeMap::new(),
                windows: BTreeMap::new(),
                messages: VecDeque::new(),
                environments: BTreeMap::new(),
            })
        });
        Self(true)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            drop(STATE.with_borrow_mut(Option::take));
            unsafe { CoUninitialize() };
        }
    }
}

fn data_folders() -> Option<(PathBuf, PathBuf)> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let mut id = DefaultHasher::new();
    std::env::current_exe().ok()?.hash(&mut id);
    let root = local.join("FFCrate").join("WebView2");
    Some((
        root.join(format!("{:016x}", id.finish())),
        root.join("Applications"),
    ))
}

struct Placement {
    key: u64,
    view: WebView,
    title: String,
    bounds: Option<(Rect, Rect)>,
    regions: Option<Vec<Rect>>,
    radius: f32,
}

#[derive(Clone, PartialEq, Eq)]
struct PlacementBounds {
    frame: WinRect,
    clip: WinRect,
    mask: WindowMask,
}

impl PlacementBounds {
    fn from_layout(
        (frame, clip): (Rect, Rect),
        regions: Option<&[Rect]>,
        radius: f32,
        scale: f32,
    ) -> Option<Self> {
        let frame = pixels(frame, scale);
        let clip = intersection(frame, pixels(clip, scale))?;
        let regions = if let Some(regions) = regions {
            let mut visible = Vec::new();
            for rect in regions {
                if let Some(rect) = intersection(clip, pixels(*rect, scale)) {
                    if rect == clip {
                        visible.clear();
                        visible.push(clip);
                        break;
                    }
                    visible.push(rect);
                }
            }
            if visible.is_empty() {
                return None;
            }
            (visible.as_slice() != [clip]).then(|| {
                visible
                    .into_iter()
                    .map(|rect| to_local(rect, clip))
                    .collect()
            })
        } else {
            None
        };
        let diameter = ((radius * scale).round() as i32)
            .saturating_mul(2)
            .min(frame.right.saturating_sub(frame.left))
            .min(frame.bottom.saturating_sub(frame.top));
        Some(Self {
            frame,
            clip,
            mask: WindowMask {
                regions,
                rounded_frame: (diameter > 0).then(|| (to_local(frame, clip), diameter)),
            },
        })
    }

    fn fullscreen(client: WinRect) -> Self {
        Self {
            frame: client,
            clip: client,
            mask: WindowMask::default(),
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
struct WindowMask {
    regions: Option<Vec<WinRect>>,
    rounded_frame: Option<(WinRect, i32)>,
}

struct Region(Handle);

impl Region {
    fn new(handle: Handle) -> Option<Self> {
        (!handle.is_null()).then_some(Self(handle))
    }

    fn rectangle(rect: WinRect) -> Option<Self> {
        Self::new(unsafe { CreateRectRgn(rect.left, rect.top, rect.right, rect.bottom) })
    }

    fn rounded(rect: WinRect, diameter: i32) -> Option<Self> {
        Self::new(unsafe {
            CreateRoundRectRgn(
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                diameter,
                diameter,
            )
        })
    }

    fn combine(&self, other: &Self, mode: i32) -> bool {
        unsafe { CombineRgn(self.0, self.0, other.0, mode) != 0 }
    }

    fn install(self, window: Handle) -> bool {
        if unsafe { SetWindowRgn(window, self.0, 1) } == 0 {
            return false;
        }
        // Windows owns the HRGN from here.
        std::mem::forget(self);
        true
    }
}

impl Drop for Region {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}

impl WindowMask {
    fn install(&self, window: Handle) -> bool {
        if self.regions.is_none() && self.rounded_frame.is_none() {
            return unsafe { SetWindowRgn(window, null_mut(), 1) != 0 };
        }
        self.create_region()
            .is_some_and(|region| region.install(window))
    }

    fn create_region(&self) -> Option<Region> {
        let rounded = self
            .rounded_frame
            .map(|(rect, diameter)| Region::rounded(rect, diameter));
        let rounded = match rounded {
            Some(region) => Some(region?),
            None => None,
        };
        let Some(regions) = &self.regions else {
            return rounded;
        };
        let (first, rest) = regions.split_first()?;
        let union = Region::rectangle(*first)?;
        for &rect in rest {
            if !union.combine(&Region::rectangle(rect)?, 2) {
                // RGN_OR
                return None;
            }
        }
        if rounded.is_some_and(|rounded| !union.combine(&rounded, 1)) {
            // RGN_AND
            return None;
        }
        Some(union)
    }
}

struct State {
    create: CreateEnvironment,
    private_data: PathBuf,
    applications: PathBuf,
    pending: BTreeMap<u64, Vec<Placement>>,
    windows: BTreeMap<u64, BTreeMap<u64, Rc<Entry>>>,
    messages: VecDeque<(Weak<Entry>, String)>,
    environments: BTreeMap<Option<String>, Environment>,
}

#[derive(Clone)]
enum Environment {
    Opening,
    Ready(Com),
    Failed,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub(super) fn stage(window: u64, root: &Node, ui: &Ui) {
    STATE.with_borrow_mut(|state| {
        if let Some(state) = state.as_mut() {
            let placements = super::super::webview::mounted(root)
                .into_iter()
                .filter_map(|node| {
                    Some(Placement {
                        key: node.key,
                        view: node.web_view.as_ref()?.clone(),
                        title: node.accessible_name.clone(),
                        bounds: ui.web_view_frame(node.key),
                        regions: node.web_view_regions.clone(),
                        radius: node.style.radius,
                    })
                })
                .collect();
            state.pending.insert(window, placements);
        }
    });
}

pub(super) fn ready(window: u64, key: u64, view: &WebView) -> bool {
    STATE.with_borrow(|state| {
        state
            .as_ref()
            .and_then(|state| state.windows.get(&window)?.get(&key))
            .is_some_and(|entry| {
                entry.status.get() == Status::Ready && entry.view.same_creation_options(view)
            })
    })
}

pub(super) fn close(window: u64) {
    let removed = STATE.with_borrow_mut(|state| {
        let state = state.as_mut()?;
        state.pending.remove(&window);
        state.windows.remove(&window)
    });
    drop(removed);
}

pub(super) fn commit(window: u64, parent: Handle, scale: f32) {
    let Some((updates, retired)) = STATE.with_borrow_mut(|state| {
        let state = state.as_mut()?;
        let placements = state.pending.remove(&window)?;
        let mut retired = state.windows.remove(&window).unwrap_or_default();
        let mut live = BTreeMap::new();
        let mut updates = Vec::new();
        for placement in placements {
            if live.contains_key(&placement.key) {
                continue;
            }
            let entry = match retired.get(&placement.key) {
                Some(entry) if entry.view.same_creation_options(&placement.view) => {
                    let entry = retired.remove(&placement.key).unwrap();
                    entry.command.set(placement.view.requested_command());
                    entry
                }
                _ => Rc::new(Entry::new(
                    window,
                    parent,
                    placement.key,
                    placement.view,
                    placement.title,
                )),
            };
            entry.bounds.replace(placement.bounds.and_then(|bounds| {
                PlacementBounds::from_layout(
                    bounds,
                    placement.regions.as_deref(),
                    placement.radius,
                    scale,
                )
            }));
            live.insert(placement.key, entry.clone());
            updates.push(entry);
        }
        if !live.is_empty() {
            state.windows.insert(window, live);
        }
        Some((updates, retired))
    }) else {
        return;
    };
    // Closing a controller and navigating can deliver COM events. All such
    // calls run after painting and outside the registry and Scene borrows.
    drop(retired);
    for entry in &updates {
        entry.retry_if_requested();
        if entry.status.get() == Status::Idle && entry.bounds.borrow().is_some() {
            match active_environment(entry.application()) {
                Environment::Ready(environment) => Entry::open(entry, &environment),
                Environment::Failed => entry.fail(),
                Environment::Opening => {}
            }
        }
        entry.apply_bounds();
        entry.apply_command();
    }
}

fn active_environment(application: Option<&str>) -> Environment {
    let namespace = application.map(str::to_owned);
    let (environment, request) = STATE.with_borrow_mut(|state| {
        let state = state.as_mut().unwrap();
        if let Some(environment) = state.environments.get(&namespace) {
            return (environment.clone(), None);
        }
        let folder = application.map_or_else(
            || state.private_data.clone(),
            |name| state.applications.join(format!("app-{name}")),
        );
        state
            .environments
            .insert(namespace.clone(), Environment::Opening);
        (Environment::Opening, Some((state.create, folder)))
    });
    if let Some((create, folder)) = request {
        let folder: Vec<_> = folder.as_os_str().encode_wide().chain([0]).collect();
        let completed = handler(ENV_COMPLETED, move |status: HResult, environment| {
            let environment = if status < 0 {
                None
            } else {
                unsafe { Com::retain(environment) }
                    .and_then(|environment| environment.query(&ENVIRONMENT_10))
            };
            finish_environment(namespace.as_deref(), environment);
        });
        if unsafe { create(null(), folder.as_ptr(), null_mut(), completed.raw()) } < 0 {
            finish_environment(application, None);
            return Environment::Failed;
        }
    }
    environment
}

fn finish_environment(application: Option<&str>, environment: Option<Com>) {
    let parents = STATE.with_borrow_mut(|state| {
        let Some(state) = state.as_mut() else {
            return Vec::new();
        };
        state.environments.insert(
            application.map(str::to_owned),
            environment.map_or(Environment::Failed, Environment::Ready),
        );
        state
            .windows
            .values()
            .filter_map(|views| {
                views
                    .values()
                    .find(|entry| entry.application() == application)
                    .map(|entry| entry.parent)
            })
            .collect()
    });
    for parent in parents {
        invalidate(parent);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Idle,
    Opening,
    Ready,
    Failed,
}

struct Entry {
    window: u64,
    parent: Handle,
    key: u64,
    view: WebView,
    title: String,
    child: Cell<Handle>,
    controller: RefCell<Option<Controller>>,
    status: Cell<Status>,
    bounds: RefCell<Option<PlacementBounds>>,
    applied: RefCell<Option<PlacementBounds>>,
    fullscreen: Cell<bool>,
    command: Cell<Option<(u64, WebCommand)>>,
    last_command: Cell<Option<u64>>,
}

struct Controller(Com);

impl Drop for Controller {
    fn drop(&mut self) {
        unsafe { self.0.call(24) }; // ICoreWebView2Controller::Close
    }
}

impl Entry {
    fn new(window: u64, parent: Handle, key: u64, view: WebView, title: String) -> Self {
        let last_command = view.requested_command().map(|(revision, _)| revision);
        Self {
            window,
            parent,
            key,
            view,
            title,
            child: Cell::new(null_mut()),
            controller: RefCell::new(None),
            status: Cell::new(Status::Idle),
            bounds: RefCell::new(None),
            applied: RefCell::new(None),
            fullscreen: Cell::new(false),
            command: Cell::new(None),
            last_command: Cell::new(last_command),
        }
    }

    fn application(&self) -> Option<&str> {
        self.view
            .persistent_profile_names()
            .map(|(application, _)| application)
    }

    fn open(this: &Rc<Self>, environment: &Com) {
        this.status.set(Status::Opening);
        let child = unsafe {
            // The child window clips the controller to a scrollport while the
            // controller keeps its full logical size and internal scroll state.
            CreateWindowExW(
                0,
                wide("Static").as_ptr(),
                wide(&this.title).as_ptr(),
                0x4600_0000,
                0,
                0,
                0,
                0,
                this.parent,
                null_mut(),
                GetModuleHandleW(null()),
                null_mut(),
            )
        };
        if child.is_null() {
            this.fail();
            return;
        }
        this.child.set(child);
        let Some(options) = (unsafe { environment.interface(20) }) else {
            this.fail();
            return;
        };
        let private = this.view.persistent_profile_names().is_none();
        let default_profile = format!("{:x}-{:x}", this.window, this.key);
        let profile = this
            .view
            .persistent_profile_names()
            .map_or(default_profile.as_str(), |(_, profile)| profile);
        if unsafe { options.set_string(4, profile) } < 0
            || unsafe { options.number(6, i32::from(private)) } < 0
        {
            this.fail();
            return;
        }
        let weak = Rc::downgrade(this);
        let completed = handler(CONTROLLER_COMPLETED, move |status: HResult, controller| {
            let value = if status < 0 {
                None
            } else {
                unsafe { Com::retain(controller) }.map(Controller)
            };
            if let Some(entry) = weak.upgrade() {
                match value {
                    Some(controller) => Entry::configure(&entry, controller),
                    None => entry.fail(),
                }
            }
        });
        type Create = unsafe extern "system" fn(Raw, Handle, Raw, Raw) -> HResult;
        if unsafe {
            environment.method::<Create>(21)(
                environment.raw(),
                child,
                options.raw(),
                completed.raw(),
            )
        } < 0
        {
            this.fail();
        }
    }

    fn configure(this: &Rc<Self>, controller: Controller) {
        let Some(browser) = (unsafe { controller.0.interface(25) }) else {
            this.fail();
            return;
        };
        let Some(settings) = (unsafe { browser.interface(3) }) else {
            this.fail();
            return;
        };
        let message = this.view.allows_scripts() && this.view.message_action() != 0;
        let options = [
            (4, this.view.allows_scripts()),
            (6, message),
            (8, false),
            (10, false),
            (12, false),
            (16, false),
        ];
        if options
            .iter()
            .any(|&(slot, enabled)| unsafe { settings.number(slot, i32::from(enabled)) } < 0)
            || !Entry::events(this, &browser, message)
        {
            this.fail();
            return;
        }
        *this.controller.borrow_mut() = Some(controller);
        let mut script = String::new();
        if message {
            script.push_str(MESSAGE_BRIDGE);
        }
        if this.view.allows_scripts()
            && let Some(init) = this.view.document_created_script()
        {
            script.push_str("\nif (window === window.top) {\n(function () {\n");
            script.push_str(init);
            script.push_str("\n}).call(window);\n}\n");
        }
        if !script.is_empty() {
            let weak = Rc::downgrade(this);
            let completed = handler(SCRIPT_COMPLETED, move |status: HResult, _| {
                if let Some(entry) = weak.upgrade() {
                    if status < 0 {
                        entry.fail();
                    } else {
                        entry.navigate();
                    }
                }
            });
            type AddScript = unsafe extern "system" fn(Raw, *const u16, Raw) -> HResult;
            let script = wide(&script);
            if unsafe {
                browser.method::<AddScript>(27)(browser.raw(), script.as_ptr(), completed.raw())
            } < 0
            {
                this.fail();
            }
        } else {
            this.navigate();
        }
    }

    fn events(this: &Rc<Self>, browser: &Com, message: bool) -> bool {
        let weak = Rc::downgrade(this);
        let navigate = handler::<Raw>(NAVIGATION_STARTING, move |_, args| {
            let Some(args) = (unsafe { Com::retain(args) }) else {
                return;
            };
            let permitted = weak.upgrade().is_some_and(|entry| {
                unsafe { args.string(3, 8192) }.is_some_and(|url| {
                    if entry.view.is_document() {
                        url == "about:blank"
                    } else {
                        entry.view.allows_navigation(&url)
                    }
                })
            });
            if !permitted {
                unsafe { args.number(8, 1) }; // put_Cancel
            }
        });
        if !unsafe { browser.subscribe(7, navigate) }
            || !unsafe { browser.subscribe(44, flag_handler(NEW_WINDOW, 6, 1)) }
            || !unsafe { browser.subscribe(23, flag_handler(PERMISSION_REQUESTED, 7, 2)) }
        {
            return false;
        }
        let Some(downloads) = browser.query(&WEB_VIEW_4) else {
            return false;
        };
        if !unsafe { downloads.subscribe(75, flag_handler(DOWNLOAD_STARTING, 5, 1)) } {
            return false;
        }
        if message {
            let weak = Rc::downgrade(this);
            let handler = handler::<Raw>(MESSAGE_RECEIVED, move |_, args| {
                if let Some(entry) = weak.upgrade() {
                    Entry::receive(&entry, args);
                }
            });
            if !unsafe { browser.subscribe(34, handler) } {
                return false;
            }
        }
        if this.view.allows_fullscreen() {
            let weak = Rc::downgrade(this);
            let handler = handler::<Raw>(FULLSCREEN_CHANGED, move |browser, _| {
                if let (Some(entry), Some(browser)) =
                    (weak.upgrade(), unsafe { Com::retain(browser) })
                {
                    entry.fullscreen.set(unsafe { browser.boolean(54) });
                    invalidate(entry.parent);
                }
            });
            if !unsafe { browser.subscribe(52, handler) } {
                return false;
            }
        }
        let weak = Rc::downgrade(this);
        let failed = handler::<Raw>(PROCESS_FAILED, move |_, _| {
            if let Some(entry) = weak.upgrade() {
                // Let the Win32 loop close the controller outside this callback.
                entry.status.set(Status::Failed);
                invalidate(entry.parent);
            }
        });
        unsafe { browser.subscribe(25, failed) }
    }

    fn receive(this: &Rc<Self>, args: Raw) {
        let Some(args) = (unsafe { Com::retain(args) }) else {
            return;
        };
        let source = unsafe { args.string(3, 8192) }.and_then(|url| Origin::parse(&url).ok());
        if !source.is_some_and(|origin| this.view.allows_message_from(&origin)) {
            return;
        }
        let value = unsafe {
            args.string(5, MAX_MESSAGE)
                .or_else(|| args.string(4, MAX_MESSAGE))
        };
        let Some(value) = value else {
            return;
        };
        STATE.with_borrow_mut(|state| {
            if let Some(state) = state.as_mut()
                && state.messages.len() < 64
            {
                state.messages.push_back((Rc::downgrade(this), value));
            }
        });
        unsafe { PostMessageW(this.parent, MESSAGE, 0, 0) };
    }

    fn navigate(&self) {
        if self.status.get() != Status::Opening {
            return;
        }
        let slot = if self.view.is_document() { 6 } else { 5 };
        if self
            .browser()
            .is_some_and(|browser| unsafe { browser.set_string(slot, self.view.source()) } >= 0)
        {
            self.status.set(Status::Ready);
            invalidate(self.parent);
        } else {
            self.fail();
        }
    }

    fn browser(&self) -> Option<Com> {
        let controller = self.controller.borrow().as_ref()?.0.clone();
        unsafe { controller.interface(25) }
    }

    fn apply_command(&self) {
        if self.status.get() != Status::Ready {
            return;
        }
        let Some((revision, command)) = self.command.take() else {
            return;
        };
        if self
            .last_command
            .get()
            .is_some_and(|applied| applied >= revision)
        {
            return;
        }
        self.last_command.set(Some(revision));
        if let Some(browser) = self.browser() {
            unsafe {
                match command {
                    WebCommand::Back if browser.boolean(38) => {
                        browser.call(40); // GoBack
                    }
                    WebCommand::Reload => {
                        browser.call(31); // Reload
                    }
                    WebCommand::Back => {}
                }
            }
        }
    }

    fn retry_if_requested(&self) {
        if self.status.get() != Status::Failed {
            return;
        }
        let Some((revision, WebCommand::Reload)) = self.command.get() else {
            return;
        };
        if self
            .last_command
            .get()
            .is_some_and(|applied| applied >= revision)
        {
            return;
        }
        self.command.set(None);
        self.last_command.set(Some(revision));
        self.dispose();
        self.fullscreen.set(false);
        self.status.set(Status::Idle);
        let namespace = self.application().map(str::to_owned);
        STATE.with_borrow_mut(|state| {
            if let Some(state) = state.as_mut()
                && matches!(
                    state.environments.get(&namespace),
                    Some(Environment::Failed)
                )
            {
                state.environments.remove(&namespace);
            }
        });
    }

    fn fail(&self) {
        self.status.set(Status::Failed);
        invalidate(self.parent);
    }

    fn apply_bounds(&self) {
        let status = self.status.get();
        if status == Status::Failed {
            self.dispose();
        }
        let child = self.child.get();
        if child.is_null() {
            return;
        }
        let bounds = {
            let bounds = self.bounds.borrow();
            let fullscreen = (status == Status::Ready && bounds.is_some() && self.fullscreen.get())
                .then(|| {
                    let mut client = WinRect::default();
                    (unsafe { GetClientRect(self.parent, &mut client) } != 0)
                        .then(|| PlacementBounds::fullscreen(client))
                })
                .flatten();
            let visible = if status == Status::Ready {
                fullscreen.as_ref().or(bounds.as_ref())
            } else {
                None
            };
            if self.applied.borrow().as_ref() == visible {
                return;
            }
            visible.cloned()
        };
        let previous = self.applied.replace(bounds.clone());
        let controller = self
            .controller
            .borrow()
            .as_ref()
            .map(|controller| controller.0.clone());
        let Some(controller) = controller else {
            return;
        };
        unsafe {
            if let Some(PlacementBounds { frame, clip, mask }) = bounds {
                let positioned = SetWindowPos(
                    child,
                    null_mut(),
                    clip.left,
                    clip.top,
                    clip.right - clip.left,
                    clip.bottom - clip.top,
                    0x0014,
                ) != 0;
                let local = to_local(frame, clip);
                type Bounds = unsafe extern "system" fn(Raw, WinRect) -> HResult;
                if !positioned
                    || (previous
                        .as_ref()
                        .is_none_or(|previous| previous.mask != mask)
                        && !mask.install(child))
                    || controller.method::<Bounds>(6)(controller.raw(), local) < 0
                    || controller.number(4, 1) < 0
                // IsVisible
                {
                    ShowWindow(child, 0);
                    self.fail();
                    return;
                }
                controller.call(23); // NotifyParentWindowPositionChanged
                ShowWindow(child, 8); // SW_SHOWNA
            } else {
                ShowWindow(child, 0);
                controller.number(4, 0);
            }
        }
    }

    fn dispose(&self) {
        self.applied.replace(None);
        let controller = self.controller.borrow_mut().take();
        drop(controller);
        let child = self.child.replace(null_mut());
        if !child.is_null() {
            unsafe { DestroyWindow(child) };
        }
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        self.dispose();
    }
}

fn flag_handler(iid: Guid, method: usize, flag: i32) -> Com {
    handler::<Raw>(iid, move |_, args| {
        if let Some(args) = unsafe { Com::retain(args) } {
            unsafe { args.number(method, flag) };
        }
    })
}

fn invalidate(parent: Handle) {
    unsafe { InvalidateRect(parent, null(), 0) };
}

fn pixels(rect: Rect, scale: f32) -> WinRect {
    let pixel = |value: f32| (value * scale).round() as i32;
    WinRect {
        left: pixel(rect.x),
        top: pixel(rect.y),
        right: pixel(rect.x + rect.width),
        bottom: pixel(rect.y + rect.height),
    }
}

fn intersection(first: WinRect, second: WinRect) -> Option<WinRect> {
    let result = WinRect {
        left: first.left.max(second.left),
        top: first.top.max(second.top),
        right: first.right.min(second.right),
        bottom: first.bottom.min(second.bottom),
    };
    (result.right > result.left && result.bottom > result.top).then_some(result)
}

fn to_local(rect: WinRect, clip: WinRect) -> WinRect {
    WinRect {
        left: rect.left.saturating_sub(clip.left),
        top: rect.top.saturating_sub(clip.top),
        right: rect.right.saturating_sub(clip.left),
        bottom: rect.bottom.saturating_sub(clip.top),
    }
}

pub(super) fn parent_position_changed(window: u64) {
    let controllers = STATE.with_borrow(|state| {
        let Some(entries) = state.as_ref().and_then(|state| state.windows.get(&window)) else {
            return Vec::new();
        };
        entries
            .values()
            .filter_map(|entry| {
                entry
                    .controller
                    .borrow()
                    .as_ref()
                    .map(|controller| controller.0.clone())
            })
            .collect()
    });
    for controller in controllers {
        unsafe { controller.call(23) };
    }
}

pub(super) fn deliver_messages(context: *mut c_void, window: u64) {
    let messages = STATE.with_borrow_mut(|state| {
        let Some(state) = state.as_mut() else {
            return Vec::new();
        };
        let mut messages = Vec::new();
        state.messages.retain(|(entry, value)| {
            let Some(entry) = entry.upgrade() else {
                return false;
            };
            if entry.window != window {
                return true;
            }
            if entry.status.get() == Status::Ready && entry.bounds.borrow().is_some() {
                messages.push((entry.key, entry.view.message_action(), value.clone()));
            }
            false
        });
        messages
    });
    if handle(window).is_null() {
        return;
    }
    for (key, action, value) in messages {
        super::super::webview::deliver(context, window, key, action, &value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_clip_to_positive_hwnd_local_rectangles() {
        let frame = Rect::new(10.0, 20.0, 60.0, 40.0);
        let scrollport = Rect::new(30.0, 25.0, 50.0, 25.0);
        let layout = (frame, scrollport);
        let regions = [
            Rect::new(10.0, 20.0, 30.0, 40.0),
            Rect::new(80.0, 25.0, 4.0, 4.0),
        ];
        let placed = PlacementBounds::from_layout(layout, Some(&regions), 3.0, 2.0).unwrap();
        let rects = placed.mask.regions.as_deref().unwrap();
        assert_eq!(rects.len(), 1);
        assert!(
            rects[0]
                == WinRect {
                    left: 0,
                    top: 0,
                    right: 20,
                    bottom: 50
                }
        );
        let (round, diameter) = placed.mask.rounded_frame.unwrap();
        assert!(
            round
                == WinRect {
                    left: -40,
                    top: -10,
                    right: 80,
                    bottom: 70
                }
        );
        assert_eq!(diameter, 12);

        assert!(PlacementBounds::from_layout(layout, Some(&[]), 0.0, 2.0).is_none());
        assert!(PlacementBounds::from_layout(layout, Some(&regions[1..]), 0.0, 2.0).is_none());
        assert!(
            PlacementBounds::from_layout(layout, Some(&[scrollport]), 0.0, 2.0)
                .unwrap()
                .mask
                .regions
                .is_none()
        );
    }
}
