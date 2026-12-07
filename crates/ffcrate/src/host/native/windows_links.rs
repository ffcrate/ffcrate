use super::{
    CONTEXT, CreateWindowExW, DefWindowProcW, DestroyWindow, GetModuleHandleW, Handle, NativeEvent,
    RegisterClassExW, WndClass, ffcrate_host_event, null, null_mut, send, wide,
};
use crate::DeepLinks;
use std::{ffi::c_void, os::windows::ffi::OsStrExt, path::Path, time::Duration};

const CLASS: &str = "FFCrate Protocol Window";
const WM_COPYDATA: u32 = 0x004a;
const LINK: usize = 0x4646_554c;

#[repr(C)]
struct CopyData {
    tag: usize,
    size: u32,
    data: *const u8,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowExW(parent: Handle, after: Handle, class: *const u16, title: *const u16)
    -> Handle;
    fn SendMessageTimeoutW(
        hwnd: Handle,
        message: u32,
        wparam: usize,
        lparam: isize,
        flags: u32,
        timeout: u32,
        result: *mut usize,
    ) -> isize;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(attributes: *const c_void, owner: i32, name: *const u16) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn GetLastError() -> u32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegSetKeyValueW(
        key: Handle,
        subkey: *const u16,
        name: *const u16,
        kind: u32,
        data: *const c_void,
        size: u32,
    ) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        hwnd: Handle,
        verb: *const u16,
        file: *const u16,
        params: *const u16,
        directory: *const u16,
        show: i32,
    ) -> Handle;
}

pub(in crate::desktop) fn open_browser(url: &str) -> Result<(), String> {
    shell_open(&wide(url)).map_err(|_| "Windows could not open the browser".into())
}

pub(in crate::desktop) fn open_file(path: &Path) -> Result<(), String> {
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    shell_open(&name).map_err(|code| format!("Windows could not open the file ({code})"))
}

fn shell_open(target: &[u16]) -> Result<(), isize> {
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            target.as_ptr(),
            null(),
            null(),
            1,
        ) as isize
    };
    if result > 32 { Ok(()) } else { Err(result) }
}

pub(in crate::desktop) fn register_deep_link(
    config: &DeepLinks,
    executable: &Path,
) -> Result<(), String> {
    let executable = executable
        .canonicalize()
        .map_err(|error| error.to_string())?;
    if !executable.is_file() {
        return Err("URL handler must be an executable file".into());
    }
    let class = format!(r"Software\Classes\{}", config.scheme());
    let write = |key: &str, name: *const u16, data: &[u16]| {
        let current_user = -2147483647_isize as Handle;
        let result = unsafe {
            RegSetKeyValueW(
                current_user,
                wide(key).as_ptr(),
                name,
                1,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        if result == 0 {
            Ok(())
        } else {
            Err(std::io::Error::from_raw_os_error(result).to_string())
        }
    };
    let mut command: Vec<u16> = alloc::vec![u16::from(b'"')];
    command.extend(executable.as_os_str().encode_wide());
    command.extend(wide("\" --ffcrate-link \"%1\""));
    write(&format!(r"{class}\shell\open\command"), null(), &command)?;
    write(&class, null(), &wide(&format!("URL:{}", config.scheme())))?;
    write(&class, wide("URL Protocol").as_ptr(), &[0])
}

pub(super) struct ProtocolHost {
    lock: Handle,
    window: Handle,
}

impl Drop for ProtocolHost {
    fn drop(&mut self) {
        unsafe {
            if !self.window.is_null() {
                DestroyWindow(self.window);
            }
            CloseHandle(self.lock);
        }
    }
}

impl ProtocolHost {
    pub(super) fn start(
        context: *mut c_void,
        config: &DeepLinks,
        activation: Option<crate::DeepLink>,
    ) -> Result<Option<Self>, String> {
        let mut arguments = std::env::args_os().skip(1);
        let link = if activation.is_some() {
            activation
        } else if arguments
            .next()
            .is_some_and(|argument| argument == "--ffcrate-link")
        {
            let link = arguments.next().and_then(|url| config.parse(url.to_str()?));
            if arguments.next().is_some() || link.is_none() {
                return Err("invalid URL activation".into());
            }
            link
        } else {
            None
        };
        let name = format!("FFCrate URI {}", config.scheme());
        let lock = unsafe { CreateMutexW(null(), 0, wide(&format!(r"Local\{name}")).as_ptr()) };
        let last_error = unsafe { GetLastError() };
        if lock.is_null() {
            return Err(std::io::Error::from_raw_os_error(last_error as i32).to_string());
        }
        let mut host = Self {
            lock,
            window: null_mut(),
        };
        let (class, title) = (wide(CLASS), wide(&name));
        let message_windows = -3_isize as Handle;
        if last_error == 183 {
            // The other instance can still be registering its message window.
            for _ in 0..30 {
                let window = unsafe {
                    FindWindowExW(message_windows, null_mut(), class.as_ptr(), title.as_ptr())
                };
                if !window.is_null() {
                    let bytes = link.as_ref().map_or("", |url| url.as_str()).as_bytes();
                    let copy = CopyData {
                        tag: LINK,
                        size: bytes.len() as u32,
                        data: bytes.as_ptr(),
                    };
                    let mut result = 0;
                    let sent = unsafe {
                        SendMessageTimeoutW(
                            window,
                            WM_COPYDATA,
                            0,
                            &copy as *const _ as isize,
                            0x0003,
                            1800,
                            &mut result,
                        )
                    };
                    if sent != 0 && result == 1 {
                        return Ok(None);
                    }
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            return Err("the running application did not receive URL activation".into());
        }
        let module = unsafe { GetModuleHandleW(null()) };
        let definition = WndClass {
            size: std::mem::size_of::<WndClass>() as u32,
            style: 0,
            procedure: Some(messages),
            class_extra: 0,
            window_extra: 0,
            module,
            large_icon: null_mut(),
            cursor: null_mut(),
            brush: null_mut(),
            menu: null(),
            name: class.as_ptr(),
            small_icon: null_mut(),
        };
        if unsafe { RegisterClassExW(&definition) } == 0 && unsafe { GetLastError() } != 1410 {
            return Err("could not register URL activation receiver".into());
        }
        host.window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                message_windows,
                null_mut(),
                module,
                null_mut(),
            )
        };
        if host.window.is_null() {
            return Err("could not start URL activation receiver".into());
        }
        if let Some(link) = link {
            send(
                context,
                0,
                NativeEvent {
                    kind: 18,
                    ..NativeEvent::default()
                },
                link.as_str(),
            );
        }
        Ok(Some(host))
    }
}

unsafe extern "system" fn messages(
    hwnd: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message != WM_COPYDATA {
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }
    let context = CONTEXT.with(std::cell::Cell::get);
    if context.is_null() || lparam == 0 {
        return 0;
    }
    let copy = unsafe { &*(lparam as *const CopyData) };
    if copy.tag != LINK || copy.size > 8192 {
        return 0;
    }
    if copy.size == 0 {
        send(
            context,
            0,
            NativeEvent {
                kind: 17,
                ..NativeEvent::default()
            },
            "",
        );
    } else if !copy.data.is_null() {
        unsafe {
            ffcrate_host_event(
                context,
                0,
                NativeEvent {
                    kind: 18,
                    ..NativeEvent::default()
                },
                copy.data,
                copy.size as usize,
            );
        }
    } else {
        return 0;
    }
    1
}
