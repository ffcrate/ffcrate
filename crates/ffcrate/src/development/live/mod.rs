//! Development-only native scene replacement. Both sides retain their own
//! allocations and communicate through a versioned C ABI and copied messages.

use std::{
    collections::BTreeMap,
    ffi::{OsString, c_void},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use crate::devtools::diagnostics::{RefreshInfo, RefreshStatus, Report};
use crate::{Action, Model, Node, Scene, View, WindowCommand};

mod build_issue;
#[path = "wire.rs"]
mod wire;

const ABI: u32 = 0x4646_0261
    + cfg!(feature = "safe-area") as u32
    + 2 * cfg!(all(feature = "dimensions", feature = "orientation")) as u32
    + 4 * cfg!(feature = "i18n") as u32
    + 8 * cfg!(feature = "webview") as u32;
const VIEW: u32 = 1;
const UPDATE: u32 = 2;
const COMMIT: u32 = 3;
const UNMOUNT: u32 = 4;
const INVALIDATED: u32 = 5;
type Sink = unsafe extern "C" fn(*mut c_void, *const u8, usize);
type Dispatch =
    unsafe extern "C" fn(*const c_void, u32, *const u8, usize, Sink, *mut c_void) -> bool;

#[doc(hidden)]
#[repr(C)]
pub struct ModuleApi {
    version: u32,
    size: u32,
    dispatch: Dispatch,
    create: extern "C" fn() -> *mut c_void,
    destroy: unsafe extern "C" fn(*mut c_void),
}
impl ModuleApi {
    #[doc(hidden)]
    pub fn for_scene<T: Scene + Default>() -> Self {
        Self {
            version: ABI,
            size: std::mem::size_of::<Self>() as u32,
            dispatch: dispatch::<T>,
            create: create_runtime,
            destroy: destroy_runtime,
        }
    }
}

/// Exports the development entry point for a cdylib. Keep persistent state in
/// the host Model. Scene calls must be synchronous and may not retain FFI pointers.
#[macro_export]
macro_rules! export_scene {
    ($scene:ty) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn ffcrate_scene_v2() -> $crate::live::ModuleApi {
            $crate::live::ModuleApi::for_scene::<$scene>()
        }
    };
}

extern "C" fn create_runtime() -> *mut c_void {
    Box::into_raw(Box::new(Rc::<crate::hooks::Runtime>::default())).cast()
}

unsafe extern "C" fn destroy_runtime(runtime: *mut c_void) {
    let _ = std::panic::catch_unwind(|| {
        drop(unsafe { Box::from_raw(runtime.cast::<Rc<crate::hooks::Runtime>>()) });
    });
}

unsafe extern "C" fn dispatch<T: Scene + Default>(
    runtime: *const c_void,
    op: u32,
    input: *const u8,
    len: usize,
    sink: Sink,
    context: *mut c_void,
) -> bool {
    std::panic::catch_unwind(|| {
        if len == 0 || len > wire::MAX_PACKET || input.is_null() || runtime.is_null() {
            return false;
        }
        let input = unsafe { std::slice::from_raw_parts(input, len) };
        let runtime = unsafe { &*runtime.cast::<Rc<crate::hooks::Runtime>>() };
        let scene = T::default();
        let output = match op {
            VIEW => {
                let Some((mut model, view)) = wire::decode::<(Model, View)>(input) else {
                    return false;
                };
                model.1 = runtime.clone();
                wire::encode(&model.render(&scene, &view))
            }
            UPDATE => {
                let Some((mut model, action)) = wire::decode::<(Model, Action)>(input) else {
                    return false;
                };
                let mut commands = Vec::new();
                model.1 = runtime.clone();
                scene.update(&mut model, &action, &mut commands);
                wire::encode(&(model, commands))
            }
            COMMIT | UNMOUNT => {
                let Some((mut model, view)) = wire::decode::<(Model, View)>(input) else {
                    return false;
                };
                model.1 = runtime.clone();
                let mut commands = Vec::new();
                if op == COMMIT {
                    scene.commit(&model, &view, &mut commands);
                } else {
                    scene.unmount(&model, &view);
                }
                wire::encode(&commands)
            }
            INVALIDATED => {
                let Some(window) = wire::decode::<u64>(input) else {
                    return false;
                };
                wire::encode(&runtime.take_invalidation(window))
            }
            _ => return false,
        };
        if output.len() > wire::MAX_PACKET {
            return false;
        }
        unsafe { sink(context, output.as_ptr(), output.len()) };
        true
    })
    .unwrap_or(false)
}

struct Loaded {
    _library: dylib::Library,
    api: ModuleApi,
    path: PathBuf,
    runtime: *mut c_void,
}

impl Loaded {
    fn open(path: PathBuf) -> Result<Self, String> {
        let library = dylib::Library::open(&path)?;
        let symbol = library.entry()?;
        let entry: unsafe extern "C" fn() -> ModuleApi = unsafe { std::mem::transmute(symbol) };
        let api = unsafe { entry() };
        if api.version != ABI || api.size as usize != std::mem::size_of::<ModuleApi>() {
            return Err("scene ABI changed; rebuild the development host".to_owned());
        }
        let runtime = (api.create)();
        Ok(Self {
            _library: library,
            api,
            path,
            runtime,
        })
    }

    fn call<T: wire::Wire, R: wire::Wire>(&self, operation: u32, request: &T) -> Option<R> {
        let input = wire::encode(request);
        let mut output = Vec::<u8>::new();
        let context = (&mut output as *mut Vec<u8>).cast();
        let success = unsafe {
            (self.api.dispatch)(
                self.runtime,
                operation,
                input.as_ptr(),
                input.len(),
                collect,
                context,
            )
        };
        success.then(|| wire::decode(&output)).flatten()
    }
}

impl Drop for Loaded {
    fn drop(&mut self) {
        // Run cleanup and free all Rust allocations while their defining module is loaded.
        unsafe { (self.api.destroy)(self.runtime) };
    }
}

unsafe extern "C" fn collect(context: *mut c_void, bytes: *const u8, length: usize) {
    if !bytes.is_null() && length <= wire::MAX_PACKET {
        let bytes = unsafe { std::slice::from_raw_parts(bytes, length) };
        unsafe { &mut *context.cast::<Vec<u8>>() }.extend_from_slice(bytes);
    }
}

/// The desktop host keeps running while Cargo builds the next scene generation.
pub struct Watch {
    root: PathBuf,
    package: String,
    paths: Vec<PathBuf>,
    cargo: OsString,
    target_dir: Option<PathBuf>,
    #[cfg(feature = "desktop")]
    monitor: Option<crate::devtools::ThreadMonitor>,
}

impl Watch {
    pub fn new(root: impl Into<PathBuf>, package: impl Into<String>) -> Self {
        let root = root.into();
        Self {
            root: std::path::absolute(&root).unwrap_or(root),
            package: package.into(),
            paths: Vec::new(),
            cargo: std::env::var_os("FFCRATE_DEV_CARGO")
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| option_env!("CARGO").unwrap_or("cargo").into()),
            target_dir: None,
            #[cfg(feature = "desktop")]
            monitor: None,
        }
    }
    pub fn path(mut self, path: impl Into<PathBuf>) -> Self {
        self.paths.push(path.into());
        self
    }
    pub fn cargo(mut self, cargo: impl Into<OsString>) -> Self {
        self.cargo = cargo.into();
        self
    }

    /// Reuse a Cargo target directory within this checkout. Relative paths
    /// resolve from the root passed to `Watch::new`.
    pub fn target_dir(mut self, directory: impl Into<PathBuf>) -> Self {
        self.target_dir = Some(directory.into());
        self
    }

    #[cfg(feature = "desktop")]
    pub fn monitor(mut self, monitor: crate::devtools::ThreadMonitor) -> Self {
        self.monitor = Some(monitor);
        self
    }
}

pub struct Reloadable<S> {
    initial: S,
    current: Option<Loaded>,
    source: String,
    transport: &'static str,
    incoming: mpsc::Receiver<ReloadEvent>,
    stop: Arc<AtomicBool>,
    log: PathBuf,
    status: Option<RefreshStatus>,
}

enum ReloadEvent {
    Built(PathBuf),
    Failed(RefreshStatus),
}

impl<S> Reloadable<S> {
    pub fn new(initial: S, watch: Watch) -> Self {
        let (target, work) = match &watch.target_dir {
            Some(directory) => {
                let target = watch.root.join(directory);
                let work = target.join("ffcrate-live");
                (target, work)
            }
            None => {
                let work = watch.root.join("target").join("ffcrate-live");
                (work.join("build"), work)
            }
        };
        let source = watch.root.display().to_string();
        let log = work.join("watch.log");
        let (send, incoming) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let worker_log = log.clone();
        thread::spawn(move || worker(watch, target, work, worker_log, worker_stop, send));
        Self {
            initial,
            current: None,
            source,
            transport: "Local Cargo build",
            incoming,
            stop,
            log,
            status: None,
        }
    }

    /// Watch a private directory for immutable, atomically published development libraries.
    pub fn staged(initial: S, directory: impl Into<PathBuf>) -> std::io::Result<Self> {
        let directory = directory.into();
        fs::create_dir_all(&directory)?;
        let log = directory.join("watch.log");
        let source = directory.display().to_string();
        let (sender, incoming) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        thread::spawn(move || {
            let mut latest = None;
            while !worker_stop.load(Ordering::Relaxed) {
                let candidate = fs::read_dir(&directory)
                    .ok()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| {
                                name.starts_with("scene-")
                                    && name.ends_with(std::env::consts::DLL_SUFFIX)
                            })
                    })
                    .max();
                if let Some(path) = candidate
                    && latest.as_ref().is_none_or(|previous| path > *previous)
                {
                    latest = Some(path.clone());
                    if sender.send(ReloadEvent::Built(path)).is_err() {
                        break;
                    }
                }
                thread::sleep(Duration::from_millis(250));
            }
        });
        Ok(Self {
            initial,
            current: None,
            source,
            transport: "Device staging directory",
            incoming,
            stop,
            log,
            status: None,
        })
    }
}

impl<S> Drop for Reloadable<S> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(loaded) = self.current.take() {
            let path = loaded.path.clone();
            drop(loaded);
            let _ = fs::remove_file(path);
        }
    }
}

impl<S: Scene> Scene for Reloadable<S> {
    fn view(&self, model: &Model, view: &View) -> Node {
        self.current
            .as_ref()
            .and_then(|module| module.call(VIEW, &(model.clone(), view.clone())))
            .unwrap_or_else(|| self.initial.view(model, view))
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        if let Some(module) = &self.current {
            if let Some((updated, effects)) = module
                .call::<_, (Model, Vec<WindowCommand>)>(UPDATE, &(model.clone(), action.clone()))
            {
                model.0 = updated.0;
                commands.extend(effects);
            } else {
                trace(
                    &self.log,
                    "rejected scene action: the active module returned an invalid response",
                );
            }
        } else {
            self.initial.update(model, action, commands);
        }
    }

    fn commit(&self, model: &Model, view: &View, commands: &mut Vec<WindowCommand>) {
        if let Some(module) = &self.current {
            if let Some(effects) =
                module.call::<_, Vec<WindowCommand>>(COMMIT, &(model.clone(), view.clone()))
            {
                commands.extend(effects);
            }
        } else {
            self.initial.commit(model, view, commands);
        }
    }

    fn take_invalidation(&self, model: &Model, window: u64) -> bool {
        self.current.as_ref().map_or_else(
            || self.initial.take_invalidation(model, window),
            |module| module.call(INVALIDATED, &window).unwrap_or(false),
        )
    }

    fn unmount(&self, model: &Model, view: &View) {
        if let Some(module) = &self.current {
            let _: Option<Vec<WindowCommand>> =
                module.call(UNMOUNT, &(model.clone(), view.clone()));
        } else {
            self.initial.unmount(model, view);
        }
    }

    fn refresh(&mut self, model: &Model, views: &[View]) -> bool {
        let mut changed = false;
        for event in self.incoming.try_iter() {
            let path = match event {
                ReloadEvent::Built(path) => path,
                ReloadEvent::Failed(status) => {
                    self.status = Some(status);
                    continue;
                }
            };
            match Loaded::open(path.clone()).and_then(|candidate| {
                let valid = views.iter().all(|view| {
                    candidate
                        .call::<_, Node>(VIEW, &(model.clone(), view.clone()))
                        .is_some()
                });
                valid
                    .then_some(candidate)
                    .ok_or_else(|| "scene validation failed".to_owned())
            }) {
                Ok(candidate) => {
                    if let Some(previous) = self.current.replace(candidate) {
                        let old = previous.path.clone();
                        drop(previous);
                        let _ = fs::remove_file(old);
                    } else {
                        for view in views {
                            self.initial.unmount(model, view);
                        }
                    }
                    trace(
                        &self.log,
                        &format!(
                            "applied {} with {} open view(s)",
                            path.display(),
                            views.len()
                        ),
                    );
                    self.status = Some(RefreshStatus::Applied);
                    changed = true;
                }
                Err(error) => {
                    trace(&self.log, &format!("kept previous scene: {error}"));
                    self.status = Some(RefreshStatus::ModuleRejected(host_error(error)));
                    let _ = fs::remove_file(path);
                }
            }
        }
        changed
    }

    fn take_refresh_status(&mut self) -> Option<RefreshStatus> {
        self.status.take()
    }

    fn refresh_info(&self) -> Option<RefreshInfo<'_>> {
        Some(RefreshInfo {
            transport: self.transport,
            source: &self.source,
            active_module: self
                .current
                .as_ref()
                .and_then(|loaded| loaded.path.file_name()?.to_str()),
        })
    }
}

fn worker(
    watch: Watch,
    target: PathBuf,
    work: PathBuf,
    log: PathBuf,
    stop: Arc<AtomicBool>,
    sender: mpsc::Sender<ReloadEvent>,
) {
    if let Err(error) = fs::create_dir_all(&work) {
        eprintln!("FFCrate live: {error}");
        let _ = sender.send(ReloadEvent::Failed(RefreshStatus::BuildFailed(host_error(
            error.to_string(),
        ))));
        return;
    }
    #[cfg(feature = "desktop")]
    let mut probe = watch
        .monitor
        .as_ref()
        .map(|monitor| monitor.probe("Fast Refresh"));
    let mut previous = None;
    let mut revision = 0_u64;
    while !stop.load(Ordering::Relaxed) {
        let mut now = BTreeMap::new();
        for path in &watch.paths {
            snapshot(&watch.root.join(path), &mut now);
        }
        if previous.as_ref() != Some(&now) {
            previous = Some(now);
            let cargo_path = Path::new(&watch.cargo);
            let mut command = Command::new(&watch.cargo);
            if let Some(bin) = cargo_path.parent().filter(|path| path.is_absolute()) {
                let inherited = std::env::var_os("PATH").unwrap_or_default();
                if let Ok(path) = std::env::join_paths(
                    std::iter::once(bin.to_path_buf()).chain(std::env::split_paths(&inherited)),
                ) {
                    command.env("PATH", path);
                }
            }
            let result = command
                .current_dir(&watch.root)
                .env("CARGO_TARGET_DIR", &target)
                .args([
                    "build",
                    "--offline",
                    "--color=never",
                    "--message-format=short",
                    "--lib",
                    "--package",
                    &watch.package,
                    "--features",
                    "live",
                ])
                .output();
            match result {
                Ok(output) if output.status.success() => {
                    revision += 1;
                    let artifact = library_name(&watch.package.replace('-', "_"));
                    let shadow = work.join(library_name(&format!(
                        "scene-{}-{revision}",
                        std::process::id()
                    )));
                    match fs::copy(target.join("debug").join(artifact), &shadow) {
                        Ok(_) => {
                            trace(&log, &format!("built {}", shadow.display()));
                            if sender.send(ReloadEvent::Built(shadow)).is_err() {
                                break;
                            }
                        }
                        Err(error) => {
                            let message = format!("Unable to copy the new scene: {error}");
                            trace(&log, &message);
                            let _ = sender.send(ReloadEvent::Failed(
                                RefreshStatus::ModuleRejected(host_error(message)),
                            ));
                        }
                    }
                }
                Ok(output) => {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    trace(&log, &format!("build failed:\n{stderr}"));
                    let report = build_issue::build_issue(&watch.root, &stderr);
                    let _ = sender.send(ReloadEvent::Failed(RefreshStatus::BuildFailed(report)));
                }
                Err(error) => {
                    let message = format!("Could not start Cargo: {error}");
                    trace(&log, &message);
                    let _ = sender.send(ReloadEvent::Failed(RefreshStatus::BuildFailed(
                        host_error(message),
                    )));
                }
            }
        }
        let pause = Duration::from_millis(220);
        #[cfg(feature = "desktop")]
        if let Some(probe) = &mut probe {
            probe.sleep(pause);
            continue;
        }
        thread::sleep(pause);
    }
}

fn host_error(message: String) -> Report {
    Report {
        error: true,
        message,
        source: None,
    }
}

fn snapshot(path: &Path, output: &mut BTreeMap<PathBuf, (u64, Option<std::time::SystemTime>)>) {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return;
    };
    if metadata.is_dir() {
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                snapshot(&entry.path(), output);
            }
        }
    } else if metadata.is_file() {
        output.insert(path.to_owned(), (metadata.len(), metadata.modified().ok()));
    }
}

fn library_name(base: &str) -> String {
    format!(
        "{}{base}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    )
}

fn trace(path: &Path, message: &str) {
    let info = format!("[pid {}] {message}\n", std::process::id());
    if let Ok(mut log) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = log.write_all(info.as_bytes());
    }
    eprint!("{info}");
}

mod dylib {
    use std::{ffi::c_void, path::Path, ptr::NonNull};

    pub(super) struct Library(NonNull<c_void>);

    #[cfg(unix)]
    mod platform {
        use super::{Path, c_void};
        use std::{
            ffi::{CStr, CString},
            os::unix::ffi::OsStrExt,
        };
        #[cfg_attr(target_os = "android", link(name = "dl"))]
        unsafe extern "C" {
            fn dlopen(name: *const std::ffi::c_char, mode: i32) -> *mut c_void;
            fn dlsym(handle: *mut c_void, name: *const std::ffi::c_char) -> *mut c_void;
            fn dlclose(handle: *mut c_void) -> i32;
            fn dlerror() -> *const std::ffi::c_char;
        }
        fn error() -> String {
            let error = unsafe { dlerror() };
            if error.is_null() {
                "dynamic loader rejected the scene".into()
            } else {
                unsafe { CStr::from_ptr(error) }
                    .to_string_lossy()
                    .into_owned()
            }
        }
        pub(super) fn open(path: &Path) -> Result<*mut c_void, String> {
            let name =
                CString::new(path.as_os_str().as_bytes()).map_err(|error| error.to_string())?;
            let handle = unsafe { dlopen(name.as_ptr(), 2) };
            if handle.is_null() {
                Err(error())
            } else {
                Ok(handle)
            }
        }
        pub(super) fn entry(handle: *mut c_void) -> Result<*mut c_void, String> {
            let ptr = unsafe { dlsym(handle, c"ffcrate_scene_v2".as_ptr()) };
            if ptr.is_null() { Err(error()) } else { Ok(ptr) }
        }
        pub(super) fn close(handle: *mut c_void) {
            unsafe {
                dlclose(handle);
            }
        }
    }
    #[cfg(windows)]
    mod platform {
        use super::{Path, c_void};
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn LoadLibraryW(name: *const u16) -> *mut c_void;
            fn GetProcAddress(handle: *mut c_void, name: *const u8) -> *mut c_void;
            fn FreeLibrary(handle: *mut c_void) -> i32;
        }
        pub(super) fn open(path: &Path) -> Result<*mut c_void, String> {
            let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            let handle = unsafe { LoadLibraryW(name.as_ptr()) };
            if handle.is_null() {
                Err(std::io::Error::last_os_error().to_string())
            } else {
                Ok(handle)
            }
        }
        pub(super) fn entry(handle: *mut c_void) -> Result<*mut c_void, String> {
            let ptr = unsafe { GetProcAddress(handle, b"ffcrate_scene_v2\0".as_ptr()) };
            if ptr.is_null() {
                Err(std::io::Error::last_os_error().to_string())
            } else {
                Ok(ptr)
            }
        }
        pub(super) fn close(handle: *mut c_void) {
            unsafe {
                FreeLibrary(handle);
            }
        }
    }

    impl Library {
        pub(super) fn open(path: &Path) -> Result<Self, String> {
            platform::open(path).map(|p| Self(NonNull::new(p).expect("loader returned a handle")))
        }
        pub(super) fn entry(&self) -> Result<*mut c_void, String> {
            platform::entry(self.0.as_ptr())
        }
    }
    impl Drop for Library {
        fn drop(&mut self) {
            platform::close(self.0.as_ptr());
        }
    }
}
