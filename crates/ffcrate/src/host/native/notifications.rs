use std::{
    collections::VecDeque,
    sync::{LazyLock, Mutex},
    time::Instant,
};

use crate::notifications::{ActivationGate, ErrorKind, NotificationEvent, Request};

#[cfg(target_os = "windows")]
#[path = "windows_notifications.rs"]
mod windows;

const MAX_COMPLETIONS: usize = 512;
type Completion = (u64, u64, NotificationEvent);
static COMPLETIONS: Mutex<VecDeque<Completion>> = Mutex::new(VecDeque::new());
static ACTIVATIONS: LazyLock<Mutex<(Instant, ActivationGate)>> =
    LazyLock::new(|| Mutex::new((Instant::now(), ActivationGate::default())));

pub(super) fn poll() -> Vec<Completion> {
    COMPLETIONS
        .lock()
        .map(|mut queue| queue.drain(..).collect())
        .unwrap_or_default()
}

fn push(window: u64, callback: u64, event: NotificationEvent) {
    let unsolicited = matches!(
        event,
        NotificationEvent::Activated(_) | NotificationEvent::Dismissed(_)
    );
    if unsolicited != (callback == 0) {
        return;
    }
    if let NotificationEvent::Activated(activation) = &event
        && let Ok(mut gate) = ACTIVATIONS.lock()
    {
        let now = gate.0.elapsed();
        if !gate.1.accept(now, activation) {
            return;
        }
    }
    if let Ok(mut queue) = COMPLETIONS.lock() {
        if queue.len() == MAX_COMPLETIONS {
            queue.pop_front();
        }
        queue.push_back((window, callback, event));
    }
}

fn error(kind: ErrorKind, message: impl Into<String>) -> NotificationEvent {
    NotificationEvent::Error {
        kind,
        message: message.into(),
    }
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn ffcrate_notification_complete(
    window: u64,
    callback: u64,
    packet: *const u8,
    length: usize,
) {
    if packet.is_null() || length > crate::notifications::wire::MAX_PACKET {
        return;
    }
    // The host keeps the UTF-8 buffer alive for this call. Only decoded, owned data escapes.
    let bytes = unsafe { std::slice::from_raw_parts(packet, length) };
    if let Some(event) = std::str::from_utf8(bytes)
        .ok()
        .and_then(NotificationEvent::decode)
    {
        push(window, callback, event);
    }
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
unsafe extern "C" {
    fn ff_notifications_command(window: u64, callback: u64, bytes: *const u8, length: usize);
}

pub(super) fn dispatch(
    window: u64,
    request: Request,
    identity: Option<&str>,
    links: Option<&crate::DeepLinks>,
) {
    if let Err(message) = request.validate() {
        push(window, request.callback, error(ErrorKind::Invalid, message));
        return;
    }
    #[cfg(target_os = "windows")]
    windows_worker(window, request, identity, links);
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
    {
        let _ = (identity, links);
        let packet = crate::notifications::wire::operation(&request.operation);
        unsafe {
            ff_notifications_command(window, request.callback, packet.as_ptr(), packet.len())
        };
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android",
        target_os = "windows"
    )))]
    {
        let _ = (identity, links);
        let result = match request.operation {
            crate::notifications::Operation::Capabilities => {
                NotificationEvent::Capabilities(Default::default())
            }
            crate::notifications::Operation::Permission
            | crate::notifications::Operation::RequestPermission => {
                NotificationEvent::Permission(crate::notifications::Permission::Unsupported)
            }
            _ => error(
                ErrorKind::Unsupported,
                "System notifications are unavailable on this host",
            ),
        };
        push(window, request.callback, result);
    }
}

#[cfg(target_os = "windows")]
fn windows_worker(
    window: u64,
    request: Request,
    identity: Option<&str>,
    links: Option<&crate::DeepLinks>,
) {
    use std::sync::{LazyLock, mpsc};
    type Job = (u64, Request, Option<String>, Option<crate::DeepLinks>);
    static WORKER: LazyLock<Option<mpsc::SyncSender<Job>>> = LazyLock::new(|| {
        let (sender, receiver) = mpsc::sync_channel::<Job>(64);
        std::thread::Builder::new()
            .name("FFCrate notifications".into())
            .spawn(move || {
                while let Ok((window, request, identity, links)) = receiver.recv() {
                    let result =
                        windows::execute(request.operation, identity.as_deref(), links.as_ref())
                            .unwrap_or_else(|failure| error(failure.kind, failure.detail));
                    push(window, request.callback, result);
                }
            })
            .ok()?;
        Some(sender)
    });
    let callback = request.callback;
    if !WORKER.as_ref().is_some_and(|worker| {
        worker
            .try_send((window, request, identity.map(str::to_owned), links.cloned()))
            .is_ok()
    }) {
        push(
            window,
            callback,
            error(ErrorKind::Busy, "The notification service is busy"),
        );
    }
}

#[cfg(target_os = "windows")]
pub(super) fn register_shortcut(
    id: &str,
    name: &str,
    executable: &std::path::Path,
) -> Result<(), String> {
    windows::register_shortcut(id, name, executable).map_err(|failure| failure.detail)
}

#[cfg(target_os = "windows")]
pub(super) fn activation_url(url: &str, config: &crate::DeepLinks, identity: Option<&str>) -> bool {
    let Some(event) = windows::decode_activation(url, config, identity) else {
        return false;
    };
    if let Some(event) = event {
        push(0, 0, NotificationEvent::Activated(event));
    }
    true
}
