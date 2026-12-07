use crate::{
    Manifest,
    localization::{Text, system_locale},
    receipt::{self, DesktopShortcut},
    require_windows_x64,
};
use std::{
    ffi::{OsString, c_void},
    fs::{self, OpenOptions},
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    ptr::null_mut,
    time::{SystemTime, UNIX_EPOCH},
};

mod registry;

const LOADER: &str = "WebView2Loader.dll";
const RECEIPT: &str = ".ffcrate-application";
const UNINSTALLER: &str = "Uninstall.exe";

struct Layout {
    directory: PathBuf,
    shortcut: PathBuf,
    key: String,
    program: String,
    legacy: bool,
}

impl Layout {
    fn resolve(manifest: &Manifest) -> Result<Self, String> {
        let local = &manifest.local;
        let program = local
            .executable
            .clone()
            .unwrap_or_else(|| "Application.exe".into());
        let key = format!(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{}",
            local
                .uninstall_name
                .as_deref()
                .unwrap_or(&manifest.application)
        );
        let mut directory = known_folder(&LOCAL_APP_DATA)?.join("Programs");
        if let Some(name) = &local.uninstall_name {
            directory.push(name);
        } else {
            directory.push(format!("FFCrate-{}", manifest.application));
        }
        let mut legacy = false;
        if let Some(location) = registry::read(&key, "InstallLocation")? {
            let registered = PathBuf::from(location);
            if !registered.is_absolute()
                || registered.parent().is_none()
                || registry::read(&key, "DisplayName")?.as_deref() != Some(manifest.name.as_str())
            {
                return Err(
                    "The Windows install registration has a different application identity.".into(),
                );
            }
            match registry::read(&key, "FFCrateApplication")? {
                Some(id) if id == manifest.application => {}
                None if local.uninstall_name.is_some()
                    && registry::read(&key, "UninstallString")?.is_some_and(|command| {
                        command.eq_ignore_ascii_case(&format!(
                            "\"{}\"",
                            registered.join(UNINSTALLER).display()
                        ))
                    })
                    && registered.join(&program).is_file()
                    && registered.join(UNINSTALLER).is_file() =>
                {
                    legacy = true;
                }
                _ => {
                    return Err(
                        "The Windows uninstall entry does not belong to this package.".into(),
                    );
                }
            }
            directory = registered;
        }
        let mut shortcut = known_folder(&PROGRAMS)?;
        if let Some(name) = &local.shortcut {
            shortcut.extend(name.split('/'));
            shortcut.set_extension("lnk");
        } else {
            let title: String = manifest
                .name
                .chars()
                .take(80)
                .map(|ch| {
                    if ch.is_alphanumeric() || matches!(ch, ' ' | '.' | '-' | '_') {
                        ch
                    } else {
                        '-'
                    }
                })
                .collect();
            shortcut.push(format!("{} ({}).lnk", title.trim(), manifest.application));
        }
        Ok(Self {
            directory,
            shortcut,
            key,
            program,
            legacy,
        })
    }

    fn register(&self, manifest: &Manifest) -> Result<(), String> {
        let program = self.directory.join(&self.program);
        let uninstaller = format!("\"{}\"", self.directory.join(UNINSTALLER).display());
        let publisher =
            registry::read(&self.key, "Publisher")?.unwrap_or_else(|| manifest.name.clone());
        registry::write(
            &self.key,
            &[
                ("DisplayName", manifest.name.clone()),
                ("Publisher", publisher),
                ("DisplayIcon", program.to_string_lossy().into_owned()),
                (
                    "InstallLocation",
                    self.directory.to_string_lossy().into_owned(),
                ),
                ("UninstallString", uninstaller.clone()),
                ("QuietUninstallString", format!("{uninstaller} /S")),
                ("DisplayVersion", manifest.installed.to_string()),
                ("FFCrateApplication", manifest.application.clone()),
            ],
        )
    }
}

pub fn validate(
    manifest: &Manifest,
    app: &[u8],
    loader: &[u8],
    uninstaller: &[u8],
) -> Result<(), String> {
    require_windows_x64(app, false)?;
    require_windows_x64(uninstaller, false)?;
    if manifest.webview2 {
        require_windows_x64(loader, true)?;
    }
    directory(manifest)?;
    Ok(())
}

pub fn directory(manifest: &Manifest) -> Result<PathBuf, String> {
    Ok(Layout::resolve(manifest)?.directory)
}

fn stamp() -> Result<u128, String> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(text)?
        .as_nanos())
}

fn plain_file(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && metadata.file_attributes() & 0x400 == 0 => Ok(true),
        Ok(_) => Err(format!(
            "{} is not a regular installation file.",
            path.display()
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(text(error)),
    }
}

fn install_lock(dir: &Path, id: &str) -> Result<fs::File, String> {
    let locks = known_folder(&LOCAL_APP_DATA)?
        .join("FFCrate Setup")
        .join("Locks");
    fs::create_dir_all(&locks).map_err(text)?;
    let handle = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0)
        .open(locks.join(format!("{id}.lock")))
        .map_err(text)?;
    let metadata = fs::symlink_metadata(dir).map_err(text)?;
    if !metadata.is_dir() || metadata.file_attributes() & 0x400 != 0 {
        return Err("The application directory cannot be a Windows reparse point.".into());
    }
    Ok(handle)
}

pub fn install(
    manifest: &Manifest,
    app: &[u8],
    loader: &[u8],
    uninstaller: &[u8],
    desktop_shortcut: bool,
) -> Result<(), String> {
    let layout = Layout::resolve(manifest)?;
    fs::create_dir_all(&layout.directory).map_err(text)?;
    let _lock = install_lock(&layout.directory, &manifest.application)?;
    let id = &manifest.application;
    let receipt = layout.directory.join(RECEIPT);
    let managed = plain_file(&receipt)?;
    let owned_desktop = if managed {
        receipt::decode(&fs::read(&receipt).map_err(text)?, id)?
    } else {
        None
    };
    let stage = layout.directory.join(format!(
        ".ffcrate-install-{}-{}",
        std::process::id(),
        stamp()?
    ));
    fs::create_dir(&stage).map_err(text)?;
    let mut scratch = Scratch(stage);
    let incoming = scratch.0.join("new");
    let previous = scratch.0.join("previous");
    fs::create_dir(&incoming).map_err(text)?;
    fs::create_dir(&previous).map_err(text)?;
    let mut files = vec![(layout.program.as_str(), app), (UNINSTALLER, uninstaller)];
    if !loader.is_empty() {
        files.push((LOADER, loader));
    }
    for (name, bytes) in &files {
        let destination = layout.directory.join(name);
        if plain_file(&destination)? {
            if !managed && !layout.legacy {
                return Err(format!(
                    "{} belongs to an existing installation.",
                    destination.display()
                ));
            }
            fs::copy(&destination, previous.join(name)).map_err(text)?;
        }
        fs::write(incoming.join(name), bytes).map_err(text)?;
    }
    if managed {
        fs::copy(&receipt, previous.join(RECEIPT)).map_err(text)?;
    }
    let menu = layout
        .shortcut
        .parent()
        .ok_or("Start menu directory is missing")?;
    fs::create_dir_all(menu).map_err(text)?;
    let pending = menu.join(format!(".ffcrate-{}-{}.lnk", std::process::id(), stamp()?));
    let rollback_shortcut = menu.join(format!(".ffcrate-{}-{}.lnk", std::process::id(), stamp()?));
    let old_shortcut = plain_file(&layout.shortcut)?;
    if old_shortcut {
        fs::copy(&layout.shortcut, &rollback_shortcut).map_err(text)?;
    }
    let mut replaced = Vec::new();
    let mut shortcut_changed = false;
    let mut created_desktop = None;
    let result = (|| {
        for (name, _) in files {
            replace_file(&incoming.join(name), &layout.directory.join(name))?;
            replaced.push(name);
        }
        save_shortcut(
            &pending,
            &layout.directory.join(&layout.program),
            &layout.directory,
        )?;
        replace_file(&pending, &layout.shortcut)?;
        shortcut_changed = true;
        if desktop_shortcut {
            created_desktop = create_desktop_shortcut(manifest, &layout, owned_desktop.as_ref())?;
        }
        let desktop = created_desktop
            .as_ref()
            .map(|(_, shortcut)| shortcut)
            .or(owned_desktop.as_ref());
        fs::write(incoming.join(RECEIPT), receipt::encode(id, desktop)).map_err(text)?;
        replace_file(&incoming.join(RECEIPT), &receipt)?;
        replaced.push(RECEIPT);
        layout.register(manifest)
    })();
    let _ = fs::remove_file(pending);
    if let Err(error) = result {
        let desktop_rollback = created_desktop.as_ref().map_or(Ok(()), |(path, shortcut)| {
            remove_owned_shortcut(path, shortcut)
        });
        let rollback = (|| {
            if shortcut_changed {
                if old_shortcut {
                    replace_file(&rollback_shortcut, &layout.shortcut)?;
                } else {
                    remove_file(&layout.shortcut)?;
                }
            }
            for name in replaced.into_iter().rev() {
                let backup = previous.join(name);
                let changed = layout.directory.join(name);
                if backup.is_file() {
                    replace_file(&backup, &changed)?;
                } else {
                    remove_file(&changed)?;
                }
            }
            Ok::<(), String>(())
        })();
        if let Err(rollback) = rollback {
            let recovery = std::mem::take(&mut scratch.0);
            return Err(format!(
                "{error} Rollback: {rollback}. Backup: {}",
                recovery.display()
            ));
        }
        let _ = fs::remove_file(rollback_shortcut);
        return match desktop_rollback {
            Ok(()) => Err(error),
            Err(cleanup) => Err(format!("{error} Desktop shortcut rollback: {cleanup}")),
        };
    }
    let _ = fs::remove_file(rollback_shortcut);
    Ok(())
}

fn matches_shortcut(path: &Path, shortcut: &DesktopShortcut) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata)
            if metadata.is_file()
                && metadata.file_attributes() & 0x400 == 0
                && metadata.len() == shortcut.contents.len() as u64 =>
        {
            match fs::read(path) {
                Ok(contents) => Ok(contents == shortcut.contents),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
                Err(error) => Err(text(error)),
            }
        }
        Ok(_) => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(text(error)),
    }
}

fn remove_owned_shortcut(path: &Path, shortcut: &DesktopShortcut) -> Result<(), String> {
    if matches_shortcut(path, shortcut)? {
        remove_file(path)?;
    }
    Ok(())
}

fn create_desktop_shortcut(
    manifest: &Manifest,
    layout: &Layout,
    owned: Option<&DesktopShortcut>,
) -> Result<Option<(PathBuf, DesktopShortcut)>, String> {
    let desktop = known_folder(&DESKTOP)?;
    if let Some(owned) = owned
        && matches_shortcut(&desktop.join(&owned.filename), owned)?
    {
        return Ok(None);
    }
    let title: String = manifest
        .local
        .uninstall_name
        .as_deref()
        .unwrap_or(&manifest.name)
        .chars()
        .take(80)
        .map(|ch| {
            if ch.is_alphanumeric() || matches!(ch, ' ' | '.' | '-' | '_') {
                ch
            } else {
                '-'
            }
        })
        .collect();
    let title = title.trim_matches([' ', '.']);
    let title = if title.is_empty() {
        &manifest.application
    } else {
        title
    };
    for index in 1..=100 {
        let filename = if index == 1 {
            format!("{title}.lnk")
        } else {
            format!("{title} ({index}).lnk")
        };
        let path = desktop.join(&filename);
        match fs::symlink_metadata(&path) {
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(text(error)),
        }
        let pending = desktop.join(format!(".ffcrate-{}-{}.lnk", std::process::id(), stamp()?));
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&pending)
            .map_err(text)?;
        let result = (|| {
            save_shortcut(
                &pending,
                &layout.directory.join(&layout.program),
                &layout.directory,
            )?;
            let contents = fs::read(&pending).map_err(text)?;
            move_file(&pending, &path, false)?;
            Ok(Some((path, DesktopShortcut { filename, contents })))
        })();
        let _ = fs::remove_file(pending);
        return result;
    }
    Err("No available name for the desktop shortcut.".into())
}

fn remove_file(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result.map_err(text),
    }
}

pub fn run_uninstaller(manifest: &Manifest, cleanup: bool, quiet: bool) -> Result<(), String> {
    let layout = Layout::resolve(manifest)?;
    if registry::read(&layout.key, "FFCrateApplication")?.as_deref()
        != Some(manifest.application.as_str())
    {
        return Err("The application receipt cannot be verified.".into());
    }
    let receipt_path = layout.directory.join(RECEIPT);
    receipt::decode(
        &fs::read(&receipt_path).map_err(text)?,
        &manifest.application,
    )?;
    let installed = layout.directory.join(UNINSTALLER);
    let running = std::env::current_exe().map_err(text)?;
    if !cleanup {
        if running.canonicalize().map_err(text)? != installed.canonicalize().map_err(text)? {
            return Err("Run the installed copy of the uninstaller.".into());
        }
        if !quiet
            && message(
                &manifest.name,
                Text::UninstallPrompt.get(system_locale()),
                0x124,
            ) != 6
        {
            return Ok(());
        }
        let scratch = std::env::temp_dir().join(format!(
            "ffcrate-uninstall-{}-{}",
            std::process::id(),
            stamp()?
        ));
        fs::create_dir(&scratch).map_err(text)?;
        let helper = scratch.join(UNINSTALLER);
        fs::copy(&running, &helper).map_err(text)?;
        std::process::Command::new(helper)
            .arg("--complete")
            .current_dir(std::env::temp_dir())
            .args(quiet.then_some("/S"))
            .spawn()
            .map_err(text)?;
        return Ok(());
    }

    let temp = std::env::temp_dir().canonicalize().map_err(text)?;
    let helper = running.canonicalize().map_err(text)?;
    let parent = helper
        .parent()
        .ok_or("Uninstall temporary folder is missing")?;
    if parent.parent() != Some(temp.as_path())
        || !parent
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("ffcrate-uninstall-"))
        || helper.file_name().and_then(|name| name.to_str()) != Some(UNINSTALLER)
    {
        return Err("The uninstall helper must be launched by the installed uninstaller.".into());
    }
    let _lock = install_lock(&layout.directory, &manifest.application)?;
    for name in [layout.program.as_str(), LOADER, UNINSTALLER, RECEIPT] {
        plain_file(&layout.directory.join(name))?;
    }
    let owned_desktop = receipt::decode(
        &fs::read(&receipt_path).map_err(text)?,
        &manifest.application,
    )?;
    remove_file(&layout.directory.join(&layout.program))?;
    remove_file(&layout.directory.join(LOADER))?;
    if let Some(owned) = owned_desktop
        && let Ok(desktop) = known_folder(&DESKTOP)
    {
        let _ = remove_owned_shortcut(&desktop.join(&owned.filename), &owned);
    }
    for attempt in 0..50 {
        match fs::remove_file(&installed) {
            Ok(()) => break,
            Err(error) if error.kind() == io::ErrorKind::NotFound => break,
            Err(error) if attempt == 49 => return Err(text(error)),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(40)),
        }
    }
    remove_file(&layout.shortcut)?;
    registry::remove(&layout.key)?;
    remove_file(&layout.directory.join(RECEIPT))?;
    let _ = fs::remove_dir(&layout.directory);
    let _ = fs::remove_file(&running);
    if let Some(scratch) = running.parent() {
        let _ = fs::remove_dir(scratch);
    }
    Ok(())
}

pub fn launch_after_setup(manifest: &Manifest) {
    loop {
        let result = (|| {
            let layout = Layout::resolve(manifest)?;
            receipt::decode(
                &fs::read(layout.directory.join(RECEIPT)).map_err(text)?,
                &manifest.application,
            )?;
            let program = layout.directory.join(&layout.program);
            if !plain_file(&program)? {
                return Err("The installed application is missing.".into());
            }
            std::process::Command::new(program)
                .current_dir(layout.directory)
                .spawn()
                .map_err(text)?;
            Ok::<(), String>(())
        })();
        let Err(error) = result else { return };
        let detail = Text::ApplicationLaunchFailed.render(
            system_locale(),
            &[("name", &manifest.name), ("detail", &error)],
        );
        if message(&manifest.name, &detail, 0x15) != 4 {
            return;
        }
    }
}

pub fn message(title: &str, content: &str, flags: u32) -> i32 {
    let title: Vec<_> = title.encode_utf16().chain([0]).collect();
    let content: Vec<_> = content.encode_utf16().chain([0]).collect();
    unsafe { MessageBoxW(null_mut(), content.as_ptr(), title.as_ptr(), flags) }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(window: *mut c_void, text: *const u16, title: *const u16, flags: u32) -> i32;
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

const LOCAL_APP_DATA: Guid = Guid(
    0xf1b32785,
    0x6fba,
    0x4fcf,
    [0x9d, 0x55, 0x7b, 0x8e, 0x7f, 0x15, 0x70, 0x91],
);
const PROGRAMS: Guid = Guid(
    0xa77f5d77,
    0x2e2b,
    0x44c3,
    [0xa6, 0xa2, 0xab, 0xa6, 0x01, 0x05, 0x4a, 0x51],
);
const DESKTOP: Guid = Guid(
    0xb4bfcc3a,
    0xdb2c,
    0x424c,
    [0xb0, 0x29, 0x7f, 0xe9, 0x9a, 0x87, 0xc6, 0x41],
);
const SHELL_LINK: Guid = Guid(0x00021401, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
const I_SHELL_LINK_W: Guid = Guid(0x000214f9, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
const I_PERSIST_FILE: Guid = Guid(0x0000010b, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetKnownFolderPath(
        id: *const Guid,
        flags: u32,
        token: *mut c_void,
        path: *mut *mut u16,
    ) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(value: *mut c_void);
    fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        class: *const Guid,
        outer: *mut c_void,
        context: u32,
        id: *const Guid,
        object: *mut *mut c_void,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn MoveFileExW(source: *const u16, target: *const u16, flags: u32) -> i32;
}

fn known_folder(id: &Guid) -> Result<PathBuf, String> {
    let mut path = null_mut();
    status(
        unsafe { SHGetKnownFolderPath(id, 0, null_mut(), &mut path) },
        "Find Windows folder",
    )?;
    if path.is_null() {
        return Err("Windows returned an empty folder path.".into());
    }
    let result = unsafe {
        let mut length = 0;
        while *path.add(length) != 0 {
            length += 1;
        }
        let result = OsString::from_wide(std::slice::from_raw_parts(path, length));
        CoTaskMemFree(path.cast());
        PathBuf::from(result)
    };
    Ok(result)
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn status(code: i32, action: &str) -> Result<(), String> {
    if code < 0 {
        Err(format!("{action}: {:#010x}", code as u32))
    } else {
        Ok(())
    }
}

fn replace_file(source: &Path, target: &Path) -> Result<(), String> {
    move_file(source, target, true)
}

fn move_file(source: &Path, target: &Path, replace: bool) -> Result<(), String> {
    let flags = 8 | u32::from(replace);
    let moved = unsafe { MoveFileExW(wide(source).as_ptr(), wide(target).as_ptr(), flags) };
    if moved == 0 {
        Err(text(io::Error::last_os_error()))
    } else {
        Ok(())
    }
}

struct Com(*mut c_void);
impl Com {
    unsafe fn slot(&self, index: usize) -> *const c_void {
        unsafe { *(*self.0.cast::<*const *const c_void>()).add(index) }
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        let release: unsafe extern "system" fn(*mut c_void) -> u32 =
            unsafe { std::mem::transmute(self.slot(2)) };
        unsafe { release(self.0) };
    }
}

struct Apartment(bool);
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn save_shortcut(link: &Path, app: &Path, directory: &Path) -> Result<(), String> {
    let initialized = unsafe { CoInitializeEx(null_mut(), 2) };
    if initialized != 0x80010106u32 as i32 {
        status(initialized, "Initialize Windows Shell")?;
    }
    let _apartment = Apartment(initialized >= 0);
    let mut raw = null_mut();
    unsafe {
        status(
            CoCreateInstance(&SHELL_LINK, null_mut(), 1, &I_SHELL_LINK_W, &mut raw),
            "Create Windows shortcut",
        )?;
        let shell = Com(raw);
        let set_path: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
            std::mem::transmute(shell.slot(20));
        let set_working_directory: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
            std::mem::transmute(shell.slot(9));
        status(set_path(raw, wide(app).as_ptr()), "Set shortcut program")?;
        status(
            set_working_directory(raw, wide(directory).as_ptr()),
            "Set shortcut directory",
        )?;
        let query: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
            std::mem::transmute(shell.slot(0));
        let mut persisted = null_mut();
        status(
            query(raw, &I_PERSIST_FILE, &mut persisted),
            "Get shortcut persistence",
        )?;
        let file = Com(persisted);
        let save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32 =
            std::mem::transmute(file.slot(6));
        status(
            save(persisted, wide(link).as_ptr(), 1),
            "Save Windows shortcut",
        )
    }
}
