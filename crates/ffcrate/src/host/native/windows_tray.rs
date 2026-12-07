use std::time::{Duration, Instant};
use std::{cell::RefCell, ffi::c_void, os::windows::ffi::OsStrExt, ptr::null_mut};

use super::{
    GetDpiForWindow, GetMonitorInfoW, Handle, MenuBarExtra, Monitor, NativeEvent,
    SetForegroundWindow, WinPoint, WinRect, WindowMode, WindowSpec, close, create_window, send,
    wide,
};

const CALLBACK: u32 = 0x8000 + 42;

#[repr(C)]
struct Notify {
    size: u32,
    window: Handle,
    id: u32,
    flags: u32,
    callback: u32,
    icon: Handle,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    timeout_or_version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: [u32; 4],
    balloon_icon: Handle,
}

#[repr(C)]
struct Identifier {
    size: u32,
    window: Handle,
    id: u32,
    guid: [u32; 4],
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(message: u32, data: *mut Notify) -> i32;
    fn Shell_NotifyIconGetRect(icon: *const Identifier, rect: *mut WinRect) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterWindowMessageW(name: *const u16) -> u32;
    fn LoadIconW(instance: Handle, name: *const u16) -> Handle;
    fn LoadImageW(
        instance: Handle,
        name: *const u16,
        kind: u32,
        w: i32,
        h: i32,
        flags: u32,
    ) -> Handle;
    fn DestroyIcon(icon: Handle) -> i32;
    fn GetCursorPos(point: *mut WinPoint) -> i32;
    fn MonitorFromPoint(point: WinPoint, flags: u32) -> Handle;
}

struct Tray {
    notify: Notify,
    made_icon: bool,
    taskbar_created: u32,
    version_four: bool,
    last_click: Option<(u16, Instant)>,
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

fn add_icon(tray: &mut Tray) -> bool {
    unsafe {
        if Shell_NotifyIconW(0, &mut tray.notify) == 0 {
            return false;
        }
        tray.version_four = Shell_NotifyIconW(4, &mut tray.notify) != 0;
        true
    }
}

pub(super) fn start(context: *mut c_void, extra: &MenuBarExtra) -> Result<(), String> {
    let owner = create_window(
        context,
        0,
        &WindowSpec::new("", "", 0, 0),
        WindowMode::TrayHost,
    )?;
    unsafe {
        let icon = extra
            .icon
            .as_ref()
            .map(|path| {
                let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
                LoadImageW(null_mut(), wide.as_ptr(), 1, 0, 0, 0x0050)
            })
            .unwrap_or(null_mut());
        let made_icon = !icon.is_null();
        let icon = if made_icon {
            icon
        } else {
            LoadIconW(null_mut(), 32512_usize as *const u16)
        };
        let mut notify: Notify = std::mem::zeroed();
        notify.size = std::mem::size_of::<Notify>() as u32;
        notify.window = owner;
        notify.id = 1;
        notify.flags = 0x87;
        notify.callback = CALLBACK;
        notify.icon = icon;
        notify.timeout_or_version = 4;
        for (dest, unit) in notify
            .tip
            .iter_mut()
            .take(127)
            .zip(extra.title.encode_utf16())
        {
            *dest = unit;
        }
        let mut tray = Tray {
            notify,
            made_icon,
            taskbar_created: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            version_four: false,
            last_click: None,
        };
        if !add_icon(&mut tray) {
            if made_icon {
                DestroyIcon(icon);
            }
            close(0);
            return Err("Windows could not register the notification-area icon".into());
        }
        TRAY.with(|slot| *slot.borrow_mut() = Some(tray));
    }
    Ok(())
}

pub(super) fn stop() {
    if let Some(mut tray) = TRAY.with(|slot| slot.borrow_mut().take()) {
        unsafe {
            Shell_NotifyIconW(2, &mut tray.notify);
            if tray.made_icon {
                DestroyIcon(tray.notify.icon);
            }
        }
        close(0);
    }
}

pub(super) fn message(context: *mut c_void, message: u32, lparam: isize) -> bool {
    let owner = TRAY.with(|slot| {
        let mut slot = slot.borrow_mut();
        let tray = slot.as_mut()?;
        if tray.taskbar_created != 0 && message == tray.taskbar_created {
            add_icon(tray);
            return Some(null_mut());
        }
        if message != CALLBACK {
            return None;
        }
        let kind = lparam as u16;
        let clicked = if tray.version_four {
            matches!(kind, 0x0400 | 0x0401 | 0x007b | 0x0202)
        } else {
            matches!(kind, 0x0202 | 0x0205)
        };
        if !clicked
            || tray.last_click.is_some_and(|(previous, at)| {
                matches!((previous, kind), (0x0202, 0x0400) | (0x0400, 0x0202))
                    && at.elapsed() < Duration::from_millis(100)
            })
        {
            return Some(null_mut());
        }
        tray.last_click = Some((kind, Instant::now()));
        Some(tray.notify.window)
    });
    if let Some(owner) = owner {
        if !owner.is_null() {
            unsafe {
                SetForegroundWindow(owner);
            }
            send(
                context,
                0,
                NativeEvent {
                    kind: 16,
                    ..Default::default()
                },
                "",
            );
        }
        return true;
    }
    false
}

pub(super) fn location(width: u32, height: u32) -> Result<(WinRect, Handle), String> {
    let (owner, icon) = TRAY
        .with(|slot| {
            slot.borrow()
                .as_ref()
                .map(|tray| (tray.notify.window, tray.notify.id))
        })
        .ok_or("the Windows notification icon is unavailable")?;
    unsafe {
        let id = Identifier {
            size: std::mem::size_of::<Identifier>() as u32,
            window: owner,
            id: icon,
            guid: [0; 4],
        };
        let mut anchor = WinRect::default();
        if Shell_NotifyIconGetRect(&id, &mut anchor) < 0 {
            let mut cursor = WinPoint::default();
            GetCursorPos(&mut cursor);
            anchor = WinRect {
                left: cursor.x,
                right: cursor.x,
                top: cursor.y,
                bottom: cursor.y,
            };
        }
        let point = WinPoint {
            x: (anchor.left + anchor.right) / 2,
            y: (anchor.top + anchor.bottom) / 2,
        };
        let mut monitor: Monitor = std::mem::zeroed();
        monitor.size = std::mem::size_of::<Monitor>() as u32;
        if GetMonitorInfoW(MonitorFromPoint(point, 2), &mut monitor) == 0 {
            return Err("cannot place the Windows tray popover".into());
        }
        let dpi = GetDpiForWindow(owner).max(96) as f32 / 96.0;
        let work = monitor.work;
        let width =
            ((width.clamp(180, 1600) as f32 * dpi).round() as i32).min(work.right - work.left);
        let height =
            ((height.clamp(120, 1600) as f32 * dpi).round() as i32).min(work.bottom - work.top);
        let left = (point.x - width / 2).clamp(work.left, work.right - width);
        let top = if anchor.top - height - 6 >= work.top {
            anchor.top - height - 6
        } else {
            anchor.bottom + 6
        }
        .clamp(work.top, work.bottom - height);
        Ok((
            WinRect {
                left,
                top,
                right: left + width,
                bottom: top + height,
            },
            owner,
        ))
    }
}
