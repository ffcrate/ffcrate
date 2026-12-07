use std::ffi::c_void;

use crate::{Action, ActionKind, Inline, Node, UiResponse, webview};
#[cfg(not(windows))]
use crate::{Rect, Ui};

use super::{RefCell, Session, dispatch::apply_effects};

#[repr(C)]
#[derive(Clone, Copy)]
#[cfg(not(windows))]
struct Text {
    bytes: *const u8,
    len: usize,
}

#[cfg(not(windows))]
impl From<&str> for Text {
    fn from(value: &str) -> Self {
        Self {
            bytes: value.as_ptr(),
            len: value.len(),
        }
    }
}

#[repr(C)]
#[cfg(not(windows))]
struct Placement {
    key: u64,
    message: u64,
    frame: Rect,
    clip: Rect,
    source: Text,
    origins: Text,
    title: Text,
    options: u32,
}

#[cfg(not(windows))]
unsafe extern "C" {
    fn ff_sync_webviews(
        context: *mut c_void,
        window: u64,
        placements: *const Placement,
        count: usize,
    );
}

pub(super) fn mounted(root: &Node) -> Vec<&Node> {
    fn add<'a>(node: &'a Node, views: &mut Vec<&'a Node>) {
        if node.web_view.is_some() {
            views.push(node);
        }
        for child in &node.children {
            add(child, views);
        }
        if let Some(document) = &node.document {
            for item in document.items() {
                if let Inline::Widget { node, .. } = item {
                    add(node, views);
                }
            }
        }
    }
    let mut nodes = Vec::new();
    add(root, &mut nodes);
    nodes
}

#[cfg(not(windows))]
pub(super) fn sync(context: *mut c_void, window: u64, root: &Node, ui: &Ui) {
    let nodes = mounted(root);
    let policies: Vec<String> = nodes
        .iter()
        .map(|node| {
            node.web_view
                .as_ref()
                .unwrap()
                .navigation_origins()
                .map(webview::Origin::as_str)
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect();
    let placements: Vec<_> = nodes
        .into_iter()
        .zip(&policies)
        .map(|(node, policy)| {
            let key = node.key;
            let view = node.web_view.as_ref().unwrap();
            let (frame, clip) = ui.web_view_frame(key).unwrap_or_default();
            Placement {
                key,
                message: view.message_action(),
                frame,
                clip,
                source: view.source().into(),
                origins: policy.as_str().into(),
                title: node.accessible_name.as_str().into(),
                options: u32::from(view.is_document())
                    | (u32::from(view.allows_scripts()) << 1)
                    | (u32::from(view.allows_fullscreen()) << 2),
            }
        })
        .collect();
    unsafe {
        ff_sync_webviews(context, window, placements.as_ptr(), placements.len());
    }
}

#[unsafe(no_mangle)]
#[cfg(not(windows))]
unsafe extern "C" fn ffcrate_web_message(
    context: *mut c_void,
    window: u64,
    key: u64,
    action: u64,
    value: Text,
) {
    if value.len > webview::MAX_MESSAGE || value.bytes.is_null() {
        return;
    }
    let bytes = unsafe { std::slice::from_raw_parts(value.bytes, value.len) };
    if let Ok(value) = std::str::from_utf8(bytes) {
        deliver(context, window, key, action, value);
    }
}

pub(super) fn deliver(context: *mut c_void, window: u64, key: u64, action: u64, value: &str) {
    if action == 0 || value.len() > webview::MAX_MESSAGE {
        return;
    }
    let result = std::panic::catch_unwind(|| {
        let host = unsafe { &*context.cast::<RefCell<Session>>() };
        let effects = {
            let Ok(mut session) = host.try_borrow_mut() else {
                return;
            };
            if !session
                .windows
                .get(&window)
                .is_some_and(|window| window.ui.web_view_frame(key).is_some())
            {
                return;
            }
            let mut received = Action::new(key, action, ActionKind::WebMessage);
            received.value = value.into();
            let mut effects = Vec::new();
            session.response(
                window,
                UiResponse {
                    actions: vec![received],
                    ..UiResponse::default()
                },
                &mut effects,
            );
            effects
        };
        apply_effects(context, host, effects);
    });
    if let Err(_error) = result {
        eprintln!("FFCrate: embedded page event panicked");
        #[cfg(debug_assertions)]
        unsafe {
            super::diagnostics::panicked(context, window, "Embedded page event panicked", &_error);
        }
    }
}
