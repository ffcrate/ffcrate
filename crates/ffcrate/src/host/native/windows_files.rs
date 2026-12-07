use super::{FileDialog, Handle, WinPoint, wide};
use std::{
    ffi::c_void,
    path::{Path, PathBuf},
    ptr::{NonNull, null_mut},
};

#[repr(C)]
struct OpenFileName {
    size: u32,
    owner: Handle,
    instance: Handle,
    filter: *const u16,
    custom: *mut u16,
    custom_len: u32,
    index: u32,
    file: *mut u16,
    file_len: u32,
    display: *mut u16,
    display_len: u32,
    directory: *const u16,
    title: *const u16,
    flags: u32,
    offset: u16,
    extension: u16,
    suffix: *const u16,
    data: isize,
    hook: Handle,
    template: *const u16,
    reserved: Handle,
    reserved2: u32,
    flags_ex: u32,
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(options: *mut OpenFileName) -> i32;
    fn GetSaveFileNameW(options: *mut OpenFileName) -> i32;
    fn CommDlgExtendedError() -> u32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn DragAcceptFiles(window: Handle, accept: i32);
    fn DragQueryPoint(drop: Handle, point: *mut WinPoint) -> i32;
    fn DragQueryFileW(drop: Handle, index: u32, path: *mut u16, capacity: u32) -> u32;
    fn DragFinish(drop: Handle);
    fn SHCreateItemFromParsingName(
        path: *const u16,
        context: Handle,
        iid: *const Guid,
        item: *mut Handle,
    ) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: Handle, flags: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        class: *const Guid,
        outer: Handle,
        context: u32,
        iid: *const Guid,
        object: *mut Handle,
    ) -> i32;
    fn CoTaskMemFree(memory: Handle);
}

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

const FILE_OPEN_DIALOG: Guid = Guid(
    0xdc1c5a9c,
    0xe88a,
    0x4dde,
    [0xa5, 0xa1, 0x60, 0xf8, 0x2a, 0x20, 0xae, 0xf7],
);
const IID_FILE_OPEN_DIALOG: Guid = Guid(
    0xd57c7288,
    0xd4ad,
    0x4768,
    [0xbe, 0x02, 0x9d, 0x96, 0x95, 0x32, 0xd9, 0x60],
);
const IID_SHELL_ITEM: Guid = Guid(
    0x43826d1e,
    0xe718,
    0x42ee,
    [0xbc, 0x55, 0xa1, 0xe2, 0x61, 0xc3, 0x7b, 0xfe],
);

#[repr(C)]
struct UnknownMethods {
    unused: [usize; 2],
    release: unsafe extern "system" fn(Handle) -> u32,
}

#[repr(C)]
struct FileDialogMethods {
    unknown: UnknownMethods,
    show: unsafe extern "system" fn(Handle, Handle) -> i32,
    file_types_and_events: [usize; 5],
    set_options: unsafe extern "system" fn(Handle, u32) -> i32,
    get_options: unsafe extern "system" fn(Handle, *mut u32) -> i32,
    set_default_folder: usize,
    set_folder: unsafe extern "system" fn(Handle, Handle) -> i32,
    folder_selection_and_name: [usize; 4],
    set_title: unsafe extern "system" fn(Handle, *const u16) -> i32,
    label_methods: [usize; 2],
    get_result: unsafe extern "system" fn(Handle, *mut Handle) -> i32,
}

#[repr(C)]
struct ShellItemMethods {
    unknown: UnknownMethods,
    binding_and_parent: [usize; 2],
    get_display_name: unsafe extern "system" fn(Handle, u32, *mut *mut u16) -> i32,
}

fn check(code: i32, action: &str) -> Result<(), String> {
    if code >= 0 {
        Ok(())
    } else {
        Err(format!("{action} (0x{:08X})", code as u32))
    }
}

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct ComObject(NonNull<c_void>);

impl ComObject {
    fn receive(action: &str, call: impl FnOnce(*mut Handle) -> i32) -> Result<Self, String> {
        let mut result = null_mut();
        check(call(&mut result), action)?;
        NonNull::new(result).map(Self).ok_or_else(|| action.into())
    }

    /// T must describe the prefix of the returned COM interface's vtable.
    unsafe fn methods<T>(&self) -> &T {
        unsafe { &**self.0.as_ptr().cast::<*const T>() }
    }

    fn handle(&self) -> Handle {
        self.0.as_ptr()
    }
}

impl Drop for ComObject {
    fn drop(&mut self) {
        unsafe { (self.methods::<UnknownMethods>().release)(self.handle()) };
    }
}

pub(super) fn choose_directory(
    owner: Handle,
    title: &str,
    initial: Option<&str>,
) -> Result<Vec<String>, String> {
    const COINIT_STA_WITHOUT_DDE: u32 = 0x2 | 0x4;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;
    const FOS_PICKFOLDERS: u32 = 0x20;
    const FOS_FORCEFILESYSTEM: u32 = 0x40;
    const FOS_NOCHANGEDIR: u32 = 0x8;
    const SIGDN_FILESYSPATH: u32 = 0x8005_8000;
    const CANCELLED: i32 = 0x8007_04c7_u32 as i32;

    check(
        unsafe { CoInitializeEx(null_mut(), COINIT_STA_WITHOUT_DDE) },
        "CoInitializeEx",
    )?;
    let _apartment = Apartment;
    let dialog = ComObject::receive("IFileOpenDialog", |out| unsafe {
        CoCreateInstance(
            &FILE_OPEN_DIALOG,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_FILE_OPEN_DIALOG,
            out,
        )
    })?;
    let methods = unsafe { dialog.methods::<FileDialogMethods>() };
    let handle = dialog.handle();
    let mut options = 0;
    check(
        unsafe { (methods.get_options)(handle, &mut options) },
        "IFileDialog::GetOptions",
    )?;
    let options = options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR;
    check(
        unsafe { (methods.set_options)(handle, options) },
        "IFileDialog::SetOptions",
    )?;
    let title = wide(title);
    check(
        unsafe { (methods.set_title)(handle, title.as_ptr()) },
        "IFileDialog::SetTitle",
    )?;

    if let Some(folder) = initial
        .map(Path::new)
        .filter(|path| path.is_absolute())
        .and_then(|path| path.ancestors().find(|folder| folder.is_dir()))
    {
        let folder = wide(&folder.to_string_lossy());
        if let Ok(item) = ComObject::receive("SHCreateItemFromParsingName", |out| unsafe {
            SHCreateItemFromParsingName(folder.as_ptr(), null_mut(), &IID_SHELL_ITEM, out)
        }) {
            unsafe { (methods.set_folder)(handle, item.handle()) };
        }
    }

    let result = unsafe { (methods.show)(handle, owner) };
    if result == CANCELLED {
        return Ok(Vec::new());
    }
    check(result, "IFileDialog::Show")?;
    let item = ComObject::receive("IFileDialog::GetResult", |out| unsafe {
        (methods.get_result)(handle, out)
    })?;
    let mut path = null_mut();
    let methods = unsafe { item.methods::<ShellItemMethods>() };
    check(
        unsafe { (methods.get_display_name)(item.handle(), SIGDN_FILESYSPATH, &mut path) },
        "IShellItem::GetDisplayName",
    )?;
    if path.is_null() {
        return Err("IShellItem::GetDisplayName returned an empty path".into());
    }
    let path = unsafe {
        let length = (0..).position(|index| *path.add(index) == 0).unwrap();
        let result = String::from_utf16(std::slice::from_raw_parts(path, length));
        CoTaskMemFree(path.cast());
        result
    };
    path.map(|path| vec![path])
        .map_err(|error| error.to_string())
}

pub(super) fn accept_drops(window: Handle) {
    unsafe { DragAcceptFiles(window, 1) };
}

pub(super) fn dropped_files(drop: Handle) -> Option<(WinPoint, Vec<String>)> {
    let mut position = WinPoint::default();
    let inside = unsafe { DragQueryPoint(drop, &mut position) } != 0;
    let mut files = Vec::new();
    if inside {
        let count = unsafe { DragQueryFileW(drop, u32::MAX, core::ptr::null_mut(), 0) }
            .min(crate::widgets::file_drop::MAX_DROPPED_FILES as u32);
        for index in 0..count {
            let length = unsafe { DragQueryFileW(drop, index, core::ptr::null_mut(), 0) };
            if !(1..=32_767).contains(&length) {
                continue;
            }
            let mut buffer = vec![0; length as usize + 1];
            let read = unsafe { DragQueryFileW(drop, index, buffer.as_mut_ptr(), length + 1) };
            if read == length
                && let Ok(path) = String::from_utf16(&buffer[..length as usize])
            {
                files.push(path);
            }
        }
    }
    unsafe { DragFinish(drop) };
    inside.then_some((position, files))
}

pub(super) fn choose(owner: Handle, dialog: &FileDialog) -> Result<Vec<String>, String> {
    let save = dialog.save_name.is_some();
    let wanted = dialog
        .extensions
        .iter()
        .map(|value| format!("*.{value}"))
        .collect::<Vec<_>>()
        .join(";");
    let filter = wide(&format!(
        "Supported files\0{}\0All files\0*.*\0",
        if wanted.is_empty() { "*.*" } else { &wanted }
    ));
    let title = wide(&dialog.title);
    let suffix = wide(dialog.extensions.first().map_or("", String::as_str));
    let mut path = vec![0_u16; 32_768];
    for (slot, value) in path
        .iter_mut()
        .take(255)
        .zip(dialog.save_name.as_deref().unwrap_or("").encode_utf16())
    {
        *slot = value;
    }
    let ok = unsafe {
        let mut options: OpenFileName = std::mem::zeroed();
        options.size = std::mem::size_of::<OpenFileName>() as u32;
        options.owner = owner;
        options.filter = filter.as_ptr();
        options.index = 1;
        options.file = path.as_mut_ptr();
        options.file_len = path.len() as u32;
        options.title = title.as_ptr();
        options.flags = 0x0008_0000 | 0x0000_0008 | 0x0000_0800;
        if save {
            options.flags |= 0x2;
            options.suffix = suffix.as_ptr();
            GetSaveFileNameW(&mut options)
        } else {
            options.flags |= 0x1000;
            if dialog.multiple {
                options.flags |= 0x200;
            }
            GetOpenFileNameW(&mut options)
        }
    };
    if ok == 0 {
        let error = unsafe { CommDlgExtendedError() };
        return if error == 0 {
            Ok(Vec::new())
        } else {
            Err(format!("Windows file dialog error 0x{error:X}"))
        };
    }
    let mut parts = path
        .split(|unit| *unit == 0)
        .take_while(|part| !part.is_empty());
    let Some(first) = parts.next() else {
        return Ok(Vec::new());
    };
    let folder = String::from_utf16_lossy(first);
    let mut files: Vec<String> = parts
        .map(|part| {
            PathBuf::from(&folder)
                .join(String::from_utf16_lossy(part))
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    if files.is_empty() {
        files.push(folder);
    }
    Ok(files)
}
