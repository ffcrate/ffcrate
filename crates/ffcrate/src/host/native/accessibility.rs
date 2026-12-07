use super::{RefCell, Session, c_void, dispatch};
use crate::AccessibilityAction;
#[cfg(not(windows))]
use crate::AccessibleNode;
#[cfg(not(windows))]
use std::fmt::Write;

pub(super) fn perform(
    context: *mut c_void,
    window: u64,
    key: u64,
    operation: u32,
    text: &str,
) -> bool {
    let action = match operation {
        1 => AccessibilityAction::Focus,
        2 => AccessibilityAction::Activate,
        3 => AccessibilityAction::SetValue(text.into()),
        4 => AccessibilityAction::ScrollForward,
        5 => AccessibilityAction::ScrollBackward,
        _ => return false,
    };
    let Some(host) = (unsafe { context.cast::<RefCell<Session>>().as_ref() }) else {
        return false;
    };
    let mut effects = Vec::new();
    {
        let Ok(mut session) = host.try_borrow_mut() else {
            return false;
        };
        let Some(response) = session.windows.get_mut(&window).and_then(|host| {
            host.accessibility_ui_mut()
                .accessibility_action(key, action)
        }) else {
            return false;
        };
        session.response(window, response, &mut effects);
    }
    dispatch::apply_effects(context, host, effects);
    true
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn ffcrate_accessibility_action(
    context: *mut c_void,
    window: u64,
    key: u64,
    action: u32,
    text: *const u8,
    length: usize,
) -> bool {
    if length > 65536 {
        return false;
    }
    let bytes = if text.is_null() || length == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(text, length) }
    };
    let Ok(value) = core::str::from_utf8(bytes) else {
        return false;
    };
    std::panic::catch_unwind(|| perform(context, window, key, action, value)).unwrap_or(false)
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn ffcrate_accessibility_read(
    context: *mut c_void,
    window: u64,
    output: *mut c_void,
    receive: unsafe extern "C" fn(*mut c_void, *const u8, usize),
) {
    let Some(host) = (unsafe { context.cast::<RefCell<Session>>().as_ref() }) else {
        return;
    };
    let json = {
        let Ok(session) = host.try_borrow() else {
            return;
        };
        let Some(host) = session.windows.get(&window) else {
            return;
        };
        encode(host.accessibility_ui().accessibility_tree())
    };
    unsafe { receive(output, json.as_ptr(), json.len()) }
}

#[cfg(not(windows))]
fn encode(nodes: &[AccessibleNode]) -> String {
    let mut text = String::from("[");
    for (index, node) in nodes.iter().enumerate() {
        if index != 0 {
            text.push(',');
        }
        let flags = u32::from(node.enabled)
            | u32::from(node.focusable) << 1
            | u32::from(node.focused) << 2
            | u32::from(node.selected) << 3
            | u32::from(node.activatable) << 4
            | u32::from(node.editable) << 5;
        let checked = node.checked.map_or(-1, |state| state as i32);
        let frame = node.frame;
        write!(
            text,
            "[\"{}\",\"{}\",{},{flags},{checked},{},{},{},{},",
            node.id, node.parent, node.role as u8, frame.x, frame.y, frame.width, frame.height
        )
        .unwrap();
        string(&mut text, &node.name);
        text.push(',');
        string(&mut text, &node.value);
        text.push(']');
    }
    text.push(']');
    text
}

#[cfg(not(windows))]
fn string(output: &mut String, text: &str) {
    output.push('"');
    for ch in text.chars() {
        match ch {
            '"' | '\\' => {
                output.push('\\');
                output.push(ch);
            }
            '\0'..='\u{1f}' => {
                write!(output, "\\u{:04x}", ch as u32).unwrap();
            }
            _ => output.push(ch),
        }
    }
    output.push('"');
}
