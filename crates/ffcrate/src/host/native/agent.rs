//! Loopback diagnostics for applications explicitly launched with the debug agent feature.
use std::{
    collections::BTreeMap,
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use super::{Effect, NativeEvent, Session, profile};
use crate::{AccessibilityAction, AccessibleNode, devtools::agent::quote};

const MAX_REQUEST: u64 = 65_536;
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);
const CAPTURE_NAMESPACE: u64 = 0xfffc_ade0_0000_0000;

pub(super) struct Endpoint {
    port: u16,
    token: String,
}

impl Endpoint {
    pub(super) fn parse(text: &str) -> Result<Self, String> {
        let (port, token) = text.trim().split_once(':').ok_or("Expected PORT:TOKEN")?;
        let port = port
            .parse()
            .ok()
            .filter(|value| *value != 0)
            .ok_or("Invalid agent port")?;
        if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("The agent token must contain 64 hexadecimal characters".into());
        }
        Ok(Self {
            port,
            token: token.into(),
        })
    }
}

pub(super) struct Bridge {
    pending: mpsc::Receiver<Request>,
    closed: Arc<AtomicBool>,
    screenshots: BTreeMap<u64, Request>,
    next_capture: u32,
}

struct Request {
    command: String,
    fields: Vec<String>,
    expires: Instant,
    answer: mpsc::SyncSender<Result<String, String>>,
}

impl Bridge {
    pub(super) fn start(endpoint: Endpoint) -> Result<Self, String> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, endpoint.port))
            .map_err(|error| format!("Cannot bind local FFCrate agent: {error}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|error| error.to_string())?;
        let (sender, pending) = mpsc::sync_channel(4);
        let closed = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&closed);
        thread::Builder::new()
            .name("FFCrate agent".into())
            .spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((socket, _)) => {
                            let _ = serve(socket, &endpoint.token, &sender);
                        }
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(12))
                        }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                        Err(_) => break,
                    }
                }
            })
            .map_err(|error| error.to_string())?;
        Ok(Self {
            pending,
            closed,
            screenshots: BTreeMap::new(),
            next_capture: 0,
        })
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
    }
}

fn serve(mut socket: TcpStream, token: &str, sender: &mpsc::SyncSender<Request>) -> io::Result<()> {
    // Accepted sockets may inherit the listener's nonblocking flag on BSD.
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut packet = Vec::new();
    BufReader::new(&mut socket)
        .take(MAX_REQUEST + 1)
        .read_until(b'\n', &mut packet)?;
    let outcome = match decode(&packet, token) {
        Ok((command, fields)) => {
            let (answer, replies) = mpsc::sync_channel(1);
            let request = Request {
                command,
                fields,
                answer,
                expires: Instant::now() + RESPONSE_TIMEOUT,
            };
            if sender.try_send(request).is_err() {
                Err("The UI is busy or closing".into())
            } else {
                replies
                    .recv_timeout(RESPONSE_TIMEOUT)
                    .unwrap_or_else(|_| Err("The UI did not respond before the deadline".into()))
            }
        }
        Err(error) => Err(error.into()),
    };
    match outcome {
        Ok(value) => writeln!(socket, "{{\"ok\":true,\"value\":{value}}}"),
        Err(error) => writeln!(socket, "{{\"ok\":false,\"error\":{}}}", quote(&error)),
    }
}

fn decode(packet: &[u8], token: &str) -> Result<(String, Vec<String>), &'static str> {
    if packet.len() as u64 > MAX_REQUEST || !packet.ends_with(b"\n") {
        return Err("Expected one bounded request line");
    }
    let packet = std::str::from_utf8(packet).map_err(|_| "Invalid UTF-8 request")?;
    let mut fields = packet.trim_end_matches('\n').split('\t');
    let provided = fields
        .next()
        .filter(|value| value.len() == token.len())
        .ok_or("Unauthorized")?;
    if provided
        .bytes()
        .zip(token.bytes())
        .fold(0, |diff, (a, b)| diff | (a ^ b))
        != 0
    {
        return Err("Unauthorized");
    }
    let command = fields.next().ok_or("Missing operation")?;
    let fields = fields
        .map(|field| {
            if !field.len().is_multiple_of(2) || !field.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                return Err("Invalid request field");
            }
            let bytes = (0..field.len())
                .step_by(2)
                .map(|offset| u8::from_str_radix(&field[offset..offset + 2], 16).unwrap())
                .collect::<Vec<_>>();
            String::from_utf8(bytes).map_err(|_| "Invalid UTF-8 field")
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((command.to_owned(), fields))
}

impl Session {
    pub(super) fn poll_agent(&mut self, effects: &mut Vec<Effect>) {
        if let Some(bridge) = &mut self.agent {
            bridge
                .screenshots
                .retain(|_, entry| Instant::now() < entry.expires);
        }
        let Some(request) = self
            .agent
            .as_ref()
            .and_then(|bridge| bridge.pending.try_recv().ok())
        else {
            return;
        };
        if Instant::now() >= request.expires {
            return;
        }
        if request.command == "screenshot" {
            self.agent_snapshot(request, effects);
            return;
        }
        let result = self.agent_request(&request.command, &request.fields, effects);
        let _ = request.answer.send(result);
    }

    fn agent_snapshot(&mut self, request: Request, effects: &mut Vec<Effect>) {
        let target = request
            .fields
            .first()
            .and_then(|field| field.parse::<u64>().ok());
        let target = target.and_then(|id| {
            if id == 0 {
                self.home_window()
            } else {
                Some(id)
            }
        });
        let area = target.and_then(|window| {
            self.model
                .dimensions(window)
                .map(|size| (window, size.window()))
        });
        let Some((window, area)) = area else {
            let _ = request
                .answer
                .send(Err("There is no presented window to capture".into()));
            return;
        };
        let bridge = self.agent.as_mut().unwrap();
        bridge.next_capture = bridge.next_capture.wrapping_add(1);
        let action = CAPTURE_NAMESPACE | u64::from(bridge.next_capture);
        bridge.screenshots.insert(action, request);
        effects.push(Effect::AgentSnapshot(
            window,
            crate::system::Request::new(
                action,
                crate::system::Operation::Snapshot,
                vec![
                    "0".into(),
                    "0".into(),
                    area.width().to_string(),
                    area.height().to_string(),
                ],
            ),
        ));
    }

    pub(super) fn agent_snapshot_result(
        &mut self,
        action: u64,
        reply: &crate::system::Reply,
    ) -> bool {
        if self.agent.is_none() || action & 0xffff_ffff_0000_0000 != CAPTURE_NAMESPACE {
            return false;
        }
        let pending = self
            .agent
            .as_mut()
            .and_then(|bridge| bridge.screenshots.remove(&action));
        let result = if let [path, width, height] = reply.fields()
            && reply.status == crate::system::Status::Ready
        {
            Ok(format!(
                "{{\"path\":{},\"width\":{},\"height\":{}}}",
                quote(path),
                width.parse::<u32>().unwrap_or(0),
                height.parse::<u32>().unwrap_or(0)
            ))
        } else {
            Err(reply.message().unwrap_or("Window capture failed").into())
        };
        if pending.is_some_and(|request| request.answer.send(result).is_ok()) {
            return true;
        }
        if reply.status == crate::system::Status::Ready
            && let Some(path) = reply.fields().first()
        {
            let _ = std::fs::remove_file(path);
        }
        true
    }

    fn agent_request(
        &mut self,
        command: &str,
        args: &[String],
        effects: &mut Vec<Effect>,
    ) -> Result<String, String> {
        if command == "windows" && args.is_empty() {
            let windows = self
                .windows
                .iter()
                .filter(|(_, window)| window.view.route != profile::ROUTE)
                .map(|(id, window)| {
                    format!(
                        "{{\"id\":\"{id}\",\"route\":{},\"presented\":{}}}",
                        quote(&window.view.route),
                        window.presented
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            return Ok(format!(
                "{{\"platform\":{},\"sdkVersion\":{},\"windows\":[{windows}]}}",
                quote(std::env::consts::OS),
                quote(crate::SDK_VERSION)
            ));
        }
        let (requested, fields) = args.split_first().ok_or("Missing window ID")?;
        let window = requested.parse::<u64>().map_err(|_| "Invalid window ID")?;
        let window = if window == 0 {
            self.home_window().ok_or("No application window")?
        } else {
            window
        };
        let entry = self
            .windows
            .get(&window)
            .filter(|entry| entry.view.route != profile::ROUTE)
            .ok_or("Unknown application window")?;
        match (command, fields) {
            ("inspect", []) => {
                self.capture_inspector();
                let entry = &self.windows[&window];
                let profile = self
                    .profile
                    .as_ref()
                    .ok_or("Enable DevTools to inspect a scene")?;
                let dimensions = self.model.dimensions(window);
                let viewport = dimensions.map_or("null".into(), |metrics| {
                    let size = metrics.window();
                    let visible = metrics.visible();
                    let safe = metrics.safe_area();
                    format!(
                        "{{\"width\":{},\"height\":{},\"visibleWidth\":{},\"visibleHeight\":{},\"scale\":{},\"safeArea\":[{},{},{},{}]}}",
                        size.width(), size.height(), visible.width(), visible.height(), metrics.scale(),
                        safe.top(), safe.right(), safe.bottom(), safe.left()
                    )
                });
                let keyboard = dimensions
                    .zip(entry.ui.keyboard_top())
                    .map_or(0.0, |(metrics, top)| {
                        (metrics.window().height() - top).max(0.0)
                    });
                let focus = entry
                    .ui
                    .focused()
                    .map_or("null".into(), |key| quote(&key.to_string()));
                let mut elements = entry.accessibility_ui().accessibility_tree().to_vec();
                elements.extend_from_slice(entry.diagnostics.accessibility_tree());
                let tree = semantics(&elements);
                let components = profile
                    .inspector
                    .agent_snapshot(window, |key| entry.ui.component_bounds(key));
                Ok(format!(
                    "{{\"window\":\"{window}\",\"platform\":{},\"sdkVersion\":{},\"route\":{},\"presented\":{},\"focused\":{focus},\"keyboardInset\":{keyboard},\"viewport\":{viewport},\"elements\":{tree},\"devtools\":{components}}}",
                    quote(std::env::consts::OS),
                    quote(crate::SDK_VERSION),
                    quote(&entry.view.route),
                    entry.presented,
                ))
            }
            ("open", [path]) => {
                let config = self
                    .links
                    .as_ref()
                    .ok_or("The app has no configured deep links")?;
                let url = config.url(path).ok_or("Invalid application route")?;
                let mut action =
                    crate::Action::new(0, config.action(), crate::ActionKind::DeepLink);
                action.value = url.as_str().into();
                self.response(
                    window,
                    crate::UiResponse {
                        actions: vec![action],
                        ..Default::default()
                    },
                    effects,
                );
                Ok("true".into())
            }
            ("focus" | "activate" | "scroll-forward" | "scroll-backward", [target]) => {
                let key = target.parse().map_err(|_| "Invalid element ID")?;
                let action = match command {
                    "focus" => AccessibilityAction::Focus,
                    "activate" => AccessibilityAction::Activate,
                    "scroll-forward" => AccessibilityAction::ScrollForward,
                    _ => AccessibilityAction::ScrollBackward,
                };
                let entry = self.windows.get_mut(&window).unwrap();
                let response = if entry
                    .diagnostics
                    .accessibility_tree()
                    .iter()
                    .any(|item| item.id == key)
                {
                    entry.diagnostics.accessibility_action(key, action)
                } else {
                    entry
                        .accessibility_ui_mut()
                        .accessibility_action(key, action)
                }
                .ok_or("The element rejected the action")?;
                self.response(window, response, effects);
                #[cfg(any(target_os = "android", target_os = "ios"))]
                if command == "focus" {
                    effects.push(Effect::AgentKeyboard(window, true));
                }
                Ok("true".into())
            }
            ("tap", [target]) => {
                let key: u64 = target.parse().map_err(|_| "Invalid element ID")?;
                let match_id = |item: &&crate::AccessibleNode| item.id == key && item.enabled;
                let overlay = entry.diagnostics.accessibility_tree().iter().find(match_id);
                let item = overlay
                    .or_else(|| {
                        entry
                            .accessibility_ui()
                            .accessibility_tree()
                            .iter()
                            .find(match_id)
                    })
                    .ok_or("No enabled element with this ID")?;
                let x = item.frame.x + item.frame.width / 2.0;
                let y = item.frame.y + item.frame.height / 2.0;
                let at = crate::Point::new(x, y);
                if overlay.is_none()
                    && (entry.diagnostics.intercepts(at) || entry.performance.contains(at))
                {
                    return Err("The element is covered by a DevTools overlay. Dismiss it or move it first.".into());
                }
                for kind in [1, 3] {
                    effects.extend(self.native_event(window, event(kind, x, y, POINTER), &[]));
                }
                #[cfg(any(target_os = "android", target_os = "ios"))]
                effects.push(Effect::AgentKeyboard(window, true));
                Ok("true".into())
            }
            ("pointer", [phase, x, y]) => {
                let kind = match phase.as_str() {
                    "down" => 1,
                    "move" => 2,
                    "up" => 3,
                    "cancel" => 4,
                    _ => return Err("Unknown pointer phase".into()),
                };
                let (x, y) = (coordinate(x)?, coordinate(y)?);
                effects.extend(self.native_event(window, event(kind, x, y, POINTER), &[]));
                #[cfg(any(target_os = "android", target_os = "ios"))]
                if kind == 3 {
                    effects.push(Effect::AgentKeyboard(window, true));
                }
                Ok("true".into())
            }
            ("type", [text]) => {
                if !entry.ui.accepts_text() {
                    return Err("Focus an editable field first".into());
                }
                effects.extend(self.native_event(window, event(7, 0.0, 0.0, 0), text.as_bytes()));
                Ok("true".into())
            }
            ("key", [key]) => {
                let code = match key.as_str() {
                    "tab" => 1,
                    "enter" => 2,
                    "escape" => 3,
                    "space" => 4,
                    "left" => 5,
                    "right" => 6,
                    "up" => 7,
                    "down" => 8,
                    "home" => 9,
                    "end" => 10,
                    "backspace" => 11,
                    "delete" => 12,
                    _ => return Err("Unknown key".into()),
                };
                effects.extend(self.native_event(window, event(6, 0.0, 0.0, code), &[]));
                Ok("true".into())
            }
            #[cfg(any(target_os = "android", target_os = "ios"))]
            ("keyboard", [state]) if matches!(state.as_str(), "show" | "hide") => {
                effects.push(Effect::AgentKeyboard(window, state == "show"));
                Ok("true".into())
            }
            ("edit-hook", [component, name, value]) => {
                self.capture_inspector();
                self.profile
                    .as_ref()
                    .ok_or("Enable DevTools to edit a hook")?
                    .inspector
                    .agent_edit_hook(window, component, name, value, &mut self.model)?;
                self.refresh_matching(effects, |key| key == window);
                Ok("true".into())
            }
            ("trace", [state]) if matches!(state.as_str(), "start" | "stop") => {
                let profile = self
                    .profile
                    .as_mut()
                    .ok_or("Enable DevTools to record a trace")?;
                let now = profile.now();
                profile.inspector.agent_trace(state == "start", now);
                if state == "start" {
                    return Ok("true".into());
                }
                profile
                    .inspector
                    .performance_report()
                    .ok_or("No completed trace".into())
            }
            ("reload", []) => {
                let views = self
                    .windows
                    .values()
                    .filter(|entry| entry.view.route != profile::ROUTE)
                    .map(|entry| entry.view.clone())
                    .collect::<Vec<_>>();
                let replaced = self.scene.refresh(&self.model, &views);
                self.report_scene_refresh();
                self.refresh(effects);
                Ok(format!("{{\"moduleReplaced\":{replaced}}}"))
            }
            _ => Err("Unsupported operation or incorrect arguments".into()),
        }
    }
}

const POINTER: u32 = u32::MAX;

fn event(kind: u32, x: f32, y: f32, code: u32) -> NativeEvent {
    NativeEvent {
        kind,
        code,
        flags: 0,
        x,
        y,
        a: 0.0,
        b: 0.0,
    }
}

fn coordinate(value: &str) -> Result<f32, String> {
    value
        .parse::<f32>()
        .ok()
        .filter(|number| number.is_finite())
        .ok_or("Invalid pointer coordinate".into())
}

fn semantics(nodes: &[AccessibleNode]) -> String {
    use std::fmt::Write as _;
    let mut out = "[".to_owned();
    for (index, node) in nodes.iter().enumerate() {
        if index != 0 {
            out.push(',');
        }
        write!(out,
            "{{\"id\":\"{}\",\"parent\":\"{}\",\"role\":{},\"name\":{},\"value\":{},\"frame\":[{},{},{},{}],\"enabled\":{},\"focusable\":{},\"focused\":{},\"editable\":{},\"activatable\":{},\"selected\":{}}}",
            node.id, node.parent, quote(&format!("{:?}", node.role)), quote(&node.name), quote(&node.value),
            node.frame.x, node.frame.y, node.frame.width, node.frame.height,
            node.enabled, node.focusable, node.focused, node.editable, node.activatable, node.selected,
        ).unwrap();
    }
    out.push(']');
    out
}
