//! Buffer exchange across the Wasm boundary. JavaScript owns DOM handles.

use std::{cell::RefCell, fmt::Write};

use ffcrate::{
    ActionKind, FileDialog, Gesture, GestureEvent, GesturePhase, Point, PointerEvent, PointerPhase,
    WindowCommand, WorkletCommand,
    web::{self, Session},
};

use crate::{Storybook, route_exists, valid_base, view_for};

#[cfg(debug_assertions)]
mod heap {
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        sync::atomic::{AtomicUsize, Ordering},
    };

    struct Meter;
    static LIVE: AtomicUsize = AtomicUsize::new(0);

    #[global_allocator]
    static ALLOCATOR: Meter = Meter;

    unsafe impl GlobalAlloc for Meter {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let pointer = unsafe { System.alloc(layout) };
            if !pointer.is_null() {
                LIVE.fetch_add(layout.size(), Ordering::Relaxed);
            }
            pointer
        }

        unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
            LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
            unsafe {
                System.dealloc(pointer, layout);
            }
        }
    }

    pub(super) fn live_bytes() -> usize {
        LIVE.load(Ordering::Relaxed)
    }
}

#[cfg(debug_assertions)]
use {
    ffcrate::devtools::{FrameCounter, diagnostics},
    std::collections::BTreeMap,
};

#[cfg(debug_assertions)]
struct WorkerFrames {
    name: String,
    frames: FrameCounter,
    finished: Option<u64>,
    watchdog: diagnostics::WorkerWatch,
}

const MAX_INPUT: u32 = 256 * 1024;

#[derive(Default)]
struct Bridge {
    input: Vec<u8>,
    output: String,
    browser: Option<Session<Storybook>>,
    #[cfg(debug_assertions)]
    frames: Option<FrameCounter>,
    #[cfg(debug_assertions)]
    workers: BTreeMap<u32, WorkerFrames>,
    #[cfg(debug_assertions)]
    inspector_dom: Option<web::Dom>,
    #[cfg(debug_assertions)]
    performance_dom: Option<web::Dom>,
    #[cfg(debug_assertions)]
    developer_dom: Option<web::Dom>,
    #[cfg(debug_assertions)]
    diagnostics_dom: Option<web::Dom>,
    #[cfg(debug_assertions)]
    diagnostics_revision: Option<u64>,
}

thread_local! {
    static BRIDGE: RefCell<Bridge> = RefCell::new(Bridge::default());
}

#[unsafe(no_mangle)]
extern "C" fn ff_protocol() -> u32 {
    15
}

#[unsafe(no_mangle)]
extern "C" fn ff_device_pose(x: f32, y: f32, z: f32, previous: u32) -> u32 {
    use ffcrate::DeviceOrientation;
    DeviceOrientation::from_gravity(x, y, z, DeviceOrientation::from_code(previous as u8)) as u32
}

#[unsafe(no_mangle)]
extern "C" fn ff_reveal_travel(width: f32, height: f32, header: f32, cover: f32) -> f32 {
    ffcrate::AdaptiveLayout::reveal_travel(
        ffcrate::Size::new(width, height),
        header,
        (cover >= 0.0).then_some(cover),
    )
}

#[unsafe(no_mangle)]
extern "C" fn ff_rebase_scroll(offset: f32, previous: f32, travel: f32) -> f32 {
    ffcrate::AdaptiveLayout::rebase_scroll(offset, previous, travel)
}

#[unsafe(no_mangle)]
extern "C" fn ff_viewport() -> bool {
    use ffcrate::{
        DeviceOrientation, Dimensions, Extent, Insets, Orientation, Rotation, ScreenOrientation,
        ViewportSample,
    };

    let Some(values) = BRIDGE.with_borrow(|bridge| {
        if bridge.input.len() != 15 * 4 {
            return None;
        }
        let mut values = [0.0; 15];
        for (value, bytes) in values.iter_mut().zip(bridge.input.chunks_exact(4)) {
            *value = f32::from_le_bytes(bytes.try_into().ok()?);
        }
        values
            .iter()
            .all(|value| value.is_finite())
            .then_some(values)
    }) else {
        return false;
    };
    let [
        width,
        height,
        visual_width,
        visual_height,
        screen_width,
        screen_height,
        scale,
        top,
        right,
        bottom,
        left,
        device,
        screen_type,
        angle,
        fullscreen,
    ] = values;
    let screen = Extent::new(screen_width, screen_height);
    let safe = Insets::new(top, right, bottom, left);
    let mut dimensions = Dimensions::new(Extent::new(width, height), scale)
        .with_visible(Extent::new(visual_width, visual_height))
        .with_safe_area_metrics(ffcrate::SafeArea::from_window(safe));
    if screen.width() > 0.0 && screen.height() > 0.0 {
        dimensions = dimensions.with_screen(screen);
    }
    let orientation = Orientation {
        device: DeviceOrientation::from_code(device as u8),
        screen: match ScreenOrientation::from_code(screen_type as u8) {
            ScreenOrientation::Unknown => ScreenOrientation::from_landscape(screen.landscape()),
            known => known,
        },
        rotation: (angle >= 0.0)
            .then(|| Rotation::from_degrees(angle as i32))
            .flatten(),
    };
    let sample =
        ViewportSample::new(dimensions, orientation).rotates_with_display(fullscreen == 1.0);
    update(|browser| {
        let window = browser.view().window;
        browser
            .model_mut()
            .publish_viewport(window, sample)
            .then(Vec::new)
    })
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
extern "C" fn ff_sticky_offset(
    previous: f32,
    track_top: f32,
    track_height: f32,
    viewport_top: f32,
    viewport_height: f32,
    panel_height: f32,
    top: f32,
    bottom: f32,
) -> f32 {
    use ffcrate::{Rect, StickySpacing};
    StickySpacing::new(top, bottom).offset(
        previous,
        Rect::new(0.0, track_top, 0.0, track_height),
        Rect::new(0.0, viewport_top, 0.0, viewport_height),
        panel_height,
    )
}

#[unsafe(no_mangle)]
extern "C" fn ff_layer_position(
    placement: u32,
    width: f32,
    height: f32,
    x: f32,
    y: f32,
    anchor_width: f32,
    anchor_height: f32,
    panel_width: f32,
    panel_height: f32,
) -> u64 {
    use ffcrate::{Placement, Rect, Size};
    let placement = match placement {
        1 => Placement::Below,
        2 => Placement::Above,
        3 => Placement::Right,
        4 => Placement::Left,
        5 => Placement::TopStart,
        6 => Placement::TopCenter,
        7 => Placement::TopEnd,
        8 => Placement::BottomStart,
        9 => Placement::BottomCenter,
        10 => Placement::BottomEnd,
        11 => Placement::Fill,
        12 => Placement::BottomDock,
        _ => Placement::Center,
    };
    let point = placement.position(
        Size::new(width, height),
        Rect::new(x, y, anchor_width, anchor_height),
        Size::new(panel_width, panel_height),
    );
    u64::from(point.x.to_bits()) | (u64::from(point.y.to_bits()) << 32)
}

#[unsafe(no_mangle)]
extern "C" fn ff_input(size: u32) -> u32 {
    if size > MAX_INPUT {
        return 0;
    }
    BRIDGE.with_borrow_mut(|bridge| {
        bridge.input.resize(size as usize, 0);
        bridge.input.as_mut_ptr() as u32
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_output() -> u32 {
    BRIDGE.with_borrow(|bridge| bridge.output.as_ptr() as u32)
}

#[unsafe(no_mangle)]
extern "C" fn ff_output_len() -> u32 {
    BRIDGE.with_borrow(|bridge| bridge.output.len() as u32)
}

#[unsafe(no_mangle)]
extern "C" fn ff_mask_edit(start: u32, end: u32, operation: u32) -> bool {
    BRIDGE.with_borrow_mut(|bridge| {
        let Ok(input) = std::str::from_utf8(&bridge.input) else {
            return false;
        };
        let mut parts = input.splitn(3, '\0');
        let (Some(pattern), Some(text), Some(insert)) = (parts.next(), parts.next(), parts.next())
        else {
            return false;
        };
        let offset = |units| {
            let mut position = 0;
            text.char_indices()
                .find_map(|(index, ch)| {
                    let reached = position >= units;
                    position += ch.len_utf16() as u32;
                    reached.then_some(index)
                })
                .unwrap_or(text.len())
        };
        let start = offset(start);
        let end = offset(end);
        let mask = ffcrate::mask::Pattern::new(pattern);
        let edit = match operation {
            1 | 2 if start == end => mask.erase(text, start, operation == 1),
            _ => mask.replace(text, start..end, insert),
        };
        let caret = edit.text[..edit.caret].encode_utf16().count();
        bridge.output = format!("{caret}\n{}", edit.text);
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_mount(hydrate: bool) -> bool {
    BRIDGE.with_borrow_mut(|bridge| {
        let Ok(value) = std::str::from_utf8(&bridge.input) else {
            return false;
        };
        let mut parts = value.split('\0');
        let (Some(base), Some(version), Some(route), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return false;
        };
        if !valid_base(base)
            || !route_exists(route)
            || version.len() != 16
            || !version.bytes().all(|ch| ch.is_ascii_hexdigit())
        {
            return false;
        }
        let scene = Storybook::new(base, version);
        let model = scene.model();
        let mut browser = Session::new(scene, model, view_for(route));
        bridge.output = if hydrate {
            browser.hydrate()
        } else {
            browser.render()
        };
        bridge.browser = Some(browser);
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_route() -> bool {
    BRIDGE.with_borrow_mut(|bridge| {
        let (Some(browser), Ok(route)) =
            (bridge.browser.as_mut(), std::str::from_utf8(&bridge.input))
        else {
            return false;
        };
        if !route_exists(route) {
            return false;
        }
        browser.navigate(route);
        bridge.output = browser.render();
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_event(kind: u32, target: u64, action: u64) -> bool {
    let Some(kind) = input_kind(kind) else {
        return false;
    };
    BRIDGE.with_borrow_mut(|bridge| {
        let (Some(browser), Ok(value)) =
            (bridge.browser.as_mut(), std::str::from_utf8(&bridge.input))
        else {
            return false;
        };
        let commands = browser.event(kind, target, action, value.into());
        bridge.output = frame(browser, commands, true);
        true
    })
}

fn input_kind(kind: u32) -> Option<ActionKind> {
    match kind {
        1 => Some(ActionKind::Press),
        2 => Some(ActionKind::Change),
        3 => Some(ActionKind::Submit),
        4 => Some(ActionKind::Key),
        5 => Some(ActionKind::AnimationEnd),
        6 => Some(ActionKind::ToastTimeout),
        8 => Some(ActionKind::MenuSelect),
        9 => Some(ActionKind::TaskFailed),
        _ => None,
    }
}

#[unsafe(no_mangle)]
extern "C" fn ff_notification_reply(action: u64, milliseconds: f64) -> bool {
    BRIDGE.with_borrow_mut(|bridge| {
        let (Some(browser), Ok(packet)) =
            (bridge.browser.as_mut(), std::str::from_utf8(&bridge.input))
        else {
            return false;
        };
        let now = std::time::Duration::from_millis(milliseconds as u64);
        let Some(commands) = browser.notification(action, packet, now) else {
            return false;
        };
        bridge.output = frame(browser, commands, false);
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_files(target: u64, action: u64) -> bool {
    BRIDGE.with_borrow_mut(|bridge| {
        let (Some(browser), Ok(payload)) =
            (bridge.browser.as_mut(), std::str::from_utf8(&bridge.input))
        else {
            return false;
        };
        let Some(commands) = browser.files(target, action, payload) else {
            return false;
        };
        bridge.output = frame(browser, commands, true);
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_picker_result(action: u64, failed: bool) -> bool {
    BRIDGE.with_borrow_mut(|bridge| {
        let (Some(browser), Ok(payload)) =
            (bridge.browser.as_mut(), std::str::from_utf8(&bridge.input))
        else {
            return false;
        };
        let result = if failed { Err(payload) } else { Ok(payload) };
        let Some(commands) = browser.file_picker_result(action, result) else {
            return false;
        };
        bridge.output = frame(browser, commands, false);
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_worklet(kind: u32, lane: u64) -> bool {
    let kind = match kind {
        1 => ActionKind::WorkletStarted,
        2 => ActionKind::WorkletProgress,
        3 => ActionKind::WorkletSucceeded,
        4 => ActionKind::WorkletFailed,
        5 => ActionKind::WorkletCancelled,
        6 => ActionKind::WorkletStopped,
        _ => return false,
    };
    BRIDGE.with_borrow_mut(|bridge| {
        let (Some(browser), Ok(value)) =
            (bridge.browser.as_mut(), std::str::from_utf8(&bridge.input))
        else {
            return false;
        };
        #[cfg(debug_assertions)]
        if kind == ActionKind::WorkletFailed {
            browser
                .inspector()
                .report_worklet_failure(crate::WINDOW, lane, value);
        }
        let commands = browser.event(kind, 0, lane, value.into());
        bridge.output = frame(browser, commands, false);
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_load_program() -> u64 {
    ffcrate_gallery_scene::LOAD_PROGRAM
}

#[unsafe(no_mangle)]
extern "C" fn ff_system_reply(callback: u64) -> bool {
    BRIDGE.with_borrow_mut(|bridge| {
        let (Some(browser), Ok(value)) =
            (bridge.browser.as_mut(), std::str::from_utf8(&bridge.input))
        else {
            return false;
        };
        if ffcrate::system::Reply::decode(value).is_none() {
            return false;
        }
        let commands = browser.event(ActionKind::System, 0, callback, value.into());
        bridge.output = frame(browser, commands, false);
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_load_batch(checksum: u32) -> u32 {
    ffcrate_gallery_scene::load_batch(checksum)
}

type Browser = Session<Storybook>;

fn frame(browser: &mut Browser, commands: Vec<WindowCommand>, save_draft: bool) -> String {
    let mut frame = browser.render();
    frame.pop();
    frame.push_str(r#","commands":"#);
    encode_commands(&mut frame, browser, commands);
    if save_draft && browser.view().route == "/form/" {
        frame.push_str(r#","draft":["#);
        web::json_string(&mut frame, browser.model().get("draft.title"));
        frame.push(',');
        web::json_string(&mut frame, browser.model().get("draft.note"));
        frame.push(']');
    }
    use ffcrate_gallery_scene::components;
    let view = browser.view();
    if let Some(slug) = components::control_slug(&view.route) {
        let mut values = components::live_controls(browser.model(), view, slug).peekable();
        if values.peek().is_some() {
            frame.push_str(r#", "controls": {"#);
            for (index, (id, value)) in values.enumerate() {
                if index > 0 {
                    frame.push(',');
                }
                web::json_string(&mut frame, id);
                frame.push(':');
                web::json_string(&mut frame, value);
            }
            frame.push('}');
        }
    }
    frame.push('}');
    frame
}

fn update(event: impl FnOnce(&mut Browser) -> Option<Vec<WindowCommand>>) -> bool {
    BRIDGE.with_borrow_mut(|bridge| {
        let Some(browser) = bridge.browser.as_mut() else {
            return false;
        };
        let Some(commands) = event(browser) else {
            return false;
        };
        bridge.output = frame(browser, commands, false);
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_is_route() -> bool {
    BRIDGE.with_borrow(|bridge| std::str::from_utf8(&bridge.input).is_ok_and(route_exists))
}

#[unsafe(no_mangle)]
extern "C" fn ff_reorder(group: u64, source: u64, target: u64) -> bool {
    update(|browser| browser.reorder(group, source, target))
}

#[unsafe(no_mangle)]
extern "C" fn ff_transfer(source: u64, item: u64, destination: u64, before: u64) -> bool {
    update(|browser| {
        browser.transfer(ffcrate::dnd::Transfer::new(
            source,
            item,
            destination,
            (before != 0).then_some(before),
        ))
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_pointer(
    key: u64,
    id: u32,
    phase: u32,
    x: f32,
    y: f32,
    milliseconds: f64,
    inside: bool,
) -> bool {
    let phase = match phase {
        1 => PointerPhase::Down,
        2 => PointerPhase::Move,
        3 => PointerPhase::Up,
        4 => PointerPhase::Cancel,
        _ => return false,
    };
    update(|browser| {
        browser.pointer(
            key,
            PointerEvent::new(id, phase, Point::new(x, y), milliseconds as u64),
            inside,
        )
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_hover(key: u64, phase: u32, x: f32, y: f32) -> bool {
    let phase = match phase {
        1 => GesturePhase::Began,
        2 => GesturePhase::Changed,
        _ => GesturePhase::Ended,
    };
    update(|browser| {
        browser.hover(
            key,
            GestureEvent::new(Gesture::HOVER, phase, Point::new(x, y)),
        )
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_tick(milliseconds: f64) -> bool {
    update(|browser| browser.tick(milliseconds as u64))
}

#[unsafe(no_mangle)]
extern "C" fn ff_item(key: u64, action: u64, item: u64) -> bool {
    update(|browser| Some(browser.item(key, action, item)))
}

#[unsafe(no_mangle)]
extern "C" fn ff_scroll(key: u64, position: f32, height: f32) -> bool {
    update(|browser| browser.scroll_list(key, position, height).then(Vec::new))
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_profile_commit(at: f64, cost: f64, nodes: u32) {
    BRIDGE.with_borrow_mut(|bridge| {
        if let Some(browser) = bridge.browser.as_mut() {
            browser.profile_present(at, cost, nodes as usize);
        }
    });
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_profile_sample(now: f64, bytes: u32) {
    BRIDGE.with_borrow_mut(|bridge| {
        let Bridge {
            browser,
            frames,
            workers,
            ..
        } = bridge;
        if let (Some(browser), Some(frames)) = (browser, frames) {
            let inspector = browser.inspector();
            inspector.thread_rate(BROWSER_MAIN, frames, now as u64, false);
            inspector.memory(Some(heap::live_bytes()), "Wasm live heap");
            inspector.memory_capacity(bytes as usize);
            let now = now as u64;
            workers.retain(|_, worker| {
                if worker
                    .finished
                    .is_some_and(|at| now.saturating_sub(at) >= 9_000)
                {
                    inspector.remove_lane(&worker.name);
                    return false;
                }
                let until = worker.finished.unwrap_or(now);
                worker.watchdog.sample(
                    inspector.diagnostics_mut(),
                    &worker.name,
                    until,
                    &worker.frames,
                );
                inspector.thread_rate(
                    &worker.name,
                    &worker.frames,
                    until,
                    worker.finished.is_some(),
                );
                true
            });
            inspector.sample_counters(now as f64);
        }
    });
}

#[cfg(debug_assertions)]
const BROWSER_MAIN: &str = "UI · browser main";

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_profile_tick(now: f64) {
    BRIDGE.with_borrow_mut(|bridge| {
        bridge
            .frames
            .get_or_insert_with(|| FrameCounter::new(now as u64))
            .tick(now as u64);
        if let Some(browser) = &mut bridge.browser {
            browser.inspector().observe_ui_callback(now);
        }
    });
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_profile_reset(now: f64) {
    BRIDGE.with_borrow_mut(|bridge| {
        bridge.frames = None;
        for worker in bridge
            .workers
            .values_mut()
            .filter(|worker| worker.finished.is_none())
        {
            worker.frames = FrameCounter::new(now as u64);
            worker.watchdog = diagnostics::WorkerWatch::default();
        }
        if let Some(browser) = &mut bridge.browser {
            browser.inspector().remove_lane(BROWSER_MAIN);
            browser.inspector().reset_ui_callbacks();
        }
    });
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_profile_worker_open(id: u32, now: f64) {
    BRIDGE.with_borrow_mut(|bridge| {
        if let Ok(name) = std::str::from_utf8(&bridge.input) {
            let name: String = name
                .chars()
                .filter(|ch| !ch.is_control())
                .take(48)
                .collect();
            bridge.workers.insert(
                id,
                WorkerFrames {
                    name: format!("Worker {name} · #{id}"),
                    frames: FrameCounter::new(now as u64),
                    finished: None,
                    watchdog: diagnostics::WorkerWatch::default(),
                },
            );
        }
    });
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_profile_worker_tick(id: u32, now: f64) {
    BRIDGE.with_borrow_mut(|bridge| {
        if let Some(worker) = bridge.workers.get_mut(&id) {
            worker.frames.tick(now as u64);
        }
    });
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_profile_worker_end(id: u32, now: f64) {
    BRIDGE.with_borrow_mut(|bridge| {
        if let Some(worker) = bridge.workers.get_mut(&id) {
            worker.finished = Some(now as u64);
        }
    });
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_diagnostics_panel() -> u32 {
    BRIDGE.with_borrow_mut(|bridge| {
        let Some(browser) = bridge.browser.as_mut() else {
            return 0;
        };
        let log = browser.inspector().diagnostics();
        let revision = Some(log.revision());
        if bridge.diagnostics_revision == revision {
            return 0;
        }
        bridge.diagnostics_revision = revision;
        let Some(root) = log.panel() else { return 1 };
        let mode = log.mode();
        let dom = web::Dom::new(&root);
        bridge.output = bridge
            .diagnostics_dom
            .as_ref()
            .map_or_else(|| dom.snapshot(), |old| dom.patches(old));
        bridge.diagnostics_dom = Some(dom);
        if mode == diagnostics::Mode::Details {
            3
        } else {
            2
        }
    })
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_diagnostics_demo(action: u64) -> u32 {
    ffcrate_gallery_scene::diagnostics_browser_case(action)
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_diagnostics_browser(kind: u32, now: f64, duration: f64, line: u32, column: u32) {
    BRIDGE.with_borrow_mut(|bridge| {
        let (Some(browser), Ok(input)) =
            (bridge.browser.as_mut(), std::str::from_utf8(&bridge.input))
        else {
            return;
        };
        let (message, file) = input.split_once('\0').unwrap_or((input, ""));
        let source = (!file.is_empty()).then(|| diagnostics::SourceFrame::new(file, line, column));
        let route = browser.diagnostic_route().to_owned();
        let log = browser.inspector().diagnostics_mut();
        match kind {
            1 | 2 => {
                let kind = if kind == 2 {
                    diagnostics::Kind::UiHang
                } else {
                    diagnostics::Kind::SlowOperation
                };
                log.timing(
                    "UI",
                    &route,
                    now,
                    diagnostics::Timing {
                        kind,
                        ..diagnostics::Timing::operation(duration)
                    },
                    message,
                    source,
                );
            }
            3 | 4 => log.report(
                "UI",
                &route,
                now,
                diagnostics::Report {
                    error: kind == 4,
                    message: message.into(),
                    source,
                },
            ),
            5..=7 => log.issue(
                match kind {
                    5 => diagnostics::Kind::RuntimeException,
                    6 => diagnostics::Kind::PromiseRejection,
                    _ => diagnostics::Kind::ResourceFailure,
                },
                "Browser",
                &route,
                now,
                message,
                source,
            ),
            _ => {}
        }
    });
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_devtools(detached: bool) -> bool {
    BRIDGE.with_borrow_mut(|bridge| {
        let Some(browser) = bridge.browser.as_mut() else {
            return false;
        };
        let dom = web::Dom::new(&browser.inspector_window_panel(detached));
        bridge.output = bridge
            .inspector_dom
            .as_ref()
            .map_or_else(|| dom.snapshot(), |old| dom.patches(old));
        bridge.inspector_dom = Some(dom);
        true
    })
}

#[cfg(all(debug_assertions, feature = "agent"))]
#[unsafe(no_mangle)]
extern "C" fn ff_agent_request(kind: u32, now: f64) -> u32 {
    BRIDGE.with_borrow_mut(|bridge| {
        let Some(browser) = bridge.browser.as_mut() else {
            return 0;
        };
        match kind {
            0 => {
                browser.capture_inspection();
                bridge.output = browser.inspector().agent_snapshot(crate::WINDOW, |_| None);
            }
            1 | 2 => {
                let inspector = browser.inspector();
                inspector.agent_trace(kind == 1, now);
                bridge.output = if kind == 1 {
                    "true".into()
                } else {
                    inspector
                        .performance_report()
                        .unwrap_or_else(|| "null".into())
                };
            }
            3 => {
                let Ok(input) = std::str::from_utf8(&bridge.input) else {
                    return 0;
                };
                let mut fields = input.splitn(3, '\0');
                let (Some(component), Some(name), Some(value)) =
                    (fields.next(), fields.next(), fields.next())
                else {
                    return 0;
                };
                match browser.agent_edit_hook(component, name, value) {
                    Ok(()) => {
                        bridge.output = frame(browser, Vec::new(), true);
                        return 2;
                    }
                    Err(error) => {
                        bridge.output.clear();
                        web::json_string(&mut bridge.output, &error);
                        return 3;
                    }
                }
            }
            _ => return 0,
        }
        1
    })
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_performance_overlay() -> bool {
    BRIDGE.with_borrow_mut(|bridge| {
        let Some(browser) = bridge.browser.as_mut() else {
            return false;
        };
        let inspector = browser.inspector();
        if !inspector.performance_visible() {
            return false;
        }
        let dom = web::Dom::new(&inspector.performance_panel(None));
        bridge.output = bridge
            .performance_dom
            .as_ref()
            .map_or_else(|| dom.snapshot(), |old| dom.patches(old));
        bridge.performance_dom = Some(dom);
        true
    })
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_developer_panel() -> u32 {
    use ffcrate::devtools::DeveloperMode;

    BRIDGE.with_borrow_mut(|bridge| {
        let Some(browser) = bridge.browser.as_mut() else {
            return 0;
        };
        let window = crate::WINDOW;
        let mode = browser.inspector().developer_mode(window);
        if mode.is_picking() {
            browser.capture_inspection();
        }
        let inspector = browser.inspector();
        let Some(panel) = inspector.developer_panel(window, None) else {
            return 0;
        };
        let dom = web::Dom::new(&panel);
        bridge.output.clear();
        write!(
            bridge.output,
            "[{},{},",
            inspector.developer_at_top(),
            inspector.developer_touch_targets()
        )
        .unwrap();
        if let Some(target) = inspector.picked_element(window) {
            bridge.output.push('[');
            web::json_string(&mut bridge.output, target.dom_id);
            bridge.output.push(',');
            web::json_string(&mut bridge.output, target.name);
            bridge.output.push(']');
        } else {
            bridge.output.push_str("null");
        }
        bridge.output.push(',');
        bridge.output.push_str(
            &bridge
                .developer_dom
                .as_ref()
                .map_or_else(|| dom.snapshot(), |old| dom.patches(old)),
        );
        bridge.output.push(']');
        bridge.developer_dom = Some(dom);
        match mode {
            DeveloperMode::Closed => 0,
            DeveloperMode::Menu => 1,
            DeveloperMode::Picker => 2,
            DeveloperMode::Selecting => 3,
        }
    })
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_devtools_pick() -> bool {
    BRIDGE.with_borrow_mut(|bridge| {
        let (Some(browser), Ok(id)) = (bridge.browser.as_mut(), std::str::from_utf8(&bridge.input))
        else {
            return false;
        };
        browser.capture_inspection();
        browser.inspector().pick_dom(crate::WINDOW, id)
    })
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_devtools_target(action: u64) -> bool {
    BRIDGE.with_borrow_mut(|bridge| {
        let Some(target) = bridge
            .browser
            .as_mut()
            .and_then(|browser| browser.inspector().highlight_row(action))
        else {
            return false;
        };
        bridge.output.clear();
        bridge.output.push('[');
        web::json_string(&mut bridge.output, target.dom_id);
        bridge.output.push(',');
        web::json_string(&mut bridge.output, target.name);
        bridge.output.push(']');
        true
    })
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
extern "C" fn ff_devtools_event(kind: u32, action: u64, now: f64) -> u32 {
    let Some(kind) = input_kind(kind) else {
        return 0;
    };
    BRIDGE.with_borrow_mut(|bridge| {
        let (Some(browser), Ok(value)) =
            (bridge.browser.as_mut(), std::str::from_utf8(&bridge.input))
        else {
            return 0;
        };
        if kind == ActionKind::Press {
            if browser.inspector().diagnostics_mut().action(action) {
                if action == diagnostics::OPEN {
                    browser.inspector().dismiss_dev_menu(crate::WINDOW);
                }
                return 0;
            }
            if action == ffcrate::devtools::TOGGLE {
                browser.inspector().dismiss_dev_menu(crate::WINDOW);
                return 2;
            }
            if action == ffcrate::devtools::CLOSE_INSPECTOR {
                return 4;
            }
            if action == ffcrate::devtools::TOGGLE_INSPECTOR_WINDOW {
                return 7;
            }
            if action == ffcrate::devtools::COPY_ELEMENT_REFERENCE {
                let Some(reference) = browser.inspector().element_reference() else {
                    return 0;
                };
                bridge.output.clear();
                web::json_string(&mut bridge.output, &reference);
                return 8;
            }
            if browser.inspector().developer_action(crate::WINDOW, action) {
                return if matches!(
                    action,
                    ffcrate::devtools::PICK_ELEMENT | ffcrate::devtools::PICK_FROM_INSPECTOR
                ) {
                    5
                } else {
                    0
                };
            }
            if action == ffcrate::devtools::COPY_PERFORMANCE_TRACE {
                let Some(report) = browser.inspector().performance_report() else {
                    return 0;
                };
                bridge.output.clear();
                web::json_string(&mut bridge.output, &report);
                return 3;
            }
            #[cfg(feature = "agent")]
            if action == ffcrate::devtools::COPY_ELEMENT_CONTEXT {
                let Some(report) = browser.inspector().agent_selected_context() else {
                    return 0;
                };
                bridge.output.clear();
                web::json_string(&mut bridge.output, &report);
                return 6;
            }
            if browser.inspector().performance_action(action, now) {
                return 0;
            }
        }
        if browser.inspect(kind, action, value) {
            bridge.output = frame(browser, Vec::new(), true);
            return 1;
        }
        0
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_restore_draft() -> bool {
    BRIDGE.with_borrow_mut(|bridge| {
        let (Some(browser), Ok(input)) =
            (bridge.browser.as_mut(), std::str::from_utf8(&bridge.input))
        else {
            return false;
        };
        let Some((title, note)) = input.split_once('\0') else {
            return false;
        };
        browser.model_mut().set("draft.title", title);
        browser.model_mut().set("draft.note", note);
        bridge.output = browser.render();
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn ff_commit() {
    BRIDGE.with_borrow_mut(|bridge| {
        let Bridge {
            browser, output, ..
        } = bridge;
        output.clear();
        if let Some(browser) = browser {
            let commands = browser.commit();
            encode_commands(output, browser, commands);
        } else {
            output.push_str("[]");
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn ff_unmount() {
    BRIDGE.with_borrow_mut(|bridge| {
        if let Some(browser) = bridge.browser.take() {
            browser.unmount();
        }
    });
}

fn encode_commands(out: &mut String, browser: &mut Browser, commands: Vec<WindowCommand>) {
    out.push('[');
    let mut first = true;
    for command in commands {
        #[cfg(debug_assertions)]
        let command = match command {
            WindowCommand::DebugDiagnostic(report) => {
                browser
                    .inspector()
                    .report_scene_diagnostic(crate::WINDOW, report);
                continue;
            }
            command => command,
        };
        if !first {
            out.push(',');
        }
        match command {
            WindowCommand::FocusWidget {
                target, select_all, ..
            } => {
                write!(out, r#"["focus","{target}",{select_all}]"#).unwrap();
            }
            WindowCommand::Worklet(command) => {
                match command {
                    WorkletCommand::Spawn {
                        lane,
                        program,
                        name,
                    } => {
                        write!(out, r#"["worklet","spawn","{lane}","{program}","#).unwrap();
                        web::json_string(out, &name);
                    }
                    WorkletCommand::Run { lane, input } => {
                        write!(out, r#"["worklet","run","{lane}","#).unwrap();
                        web::json_string(out, &input);
                    }
                    WorkletCommand::Cancel(lane) => {
                        write!(out, r#"["worklet","cancel","{lane}""#).unwrap()
                    }
                    WorkletCommand::Stop(lane) => {
                        write!(out, r#"["worklet","stop","{lane}""#).unwrap()
                    }
                }
                out.push(']');
            }
            WindowCommand::OpenBrowser(url) => {
                out.push_str(r#"["browser","#);
                web::json_string(out, &url);
                out.push(']');
            }
            WindowCommand::Notification(request) => {
                use ffcrate::notifications::{ErrorKind, NotificationEvent, wire};
                if let Err(message) = request.validate() {
                    write!(out, r#"["notification-error","{}","#, request.callback).unwrap();
                    web::json_string(
                        out,
                        &NotificationEvent::Error {
                            kind: ErrorKind::Invalid,
                            message: message.into(),
                        }
                        .encode(),
                    );
                } else {
                    write!(out, r#"["notification","{}","#, request.callback).unwrap();
                    web::json_string(out, &wire::operation(&request.operation));
                }
                out.push(']');
            }
            WindowCommand::System(request) => {
                write!(out, r#"["system","{}","#, request.action).unwrap();
                web::json_string(out, &request.encode());
                out.push(']');
            }
            WindowCommand::CopyText(text) => {
                out.push_str(r#"["copy","#);
                web::json_string(out, &text);
                out.push(']');
            }
            WindowCommand::ReleaseFile(source) => {
                out.push_str(r#"["release-file","#);
                web::json_string(out, &source);
                out.push(']');
            }
            WindowCommand::ChooseFiles { action, dialog } => {
                encode_picker(out, browser, action, dialog, None);
            }
            WindowCommand::ChoosePhotos { action, picker } => {
                let limit = picker.limit.clamp(1, 100);
                let dialog = picker.file_dialog().multiple(limit > 1);
                encode_picker(out, browser, action, dialog, Some(limit));
            }
            WindowCommand::ChooseDirectory { action, .. } => {
                encode_picker_error(
                    out,
                    action,
                    "A browser cannot return a local directory path.",
                );
            }
            WindowCommand::ExportDocuments { action, .. } => {
                encode_picker_error(
                    out,
                    action,
                    "A browser cannot export documents from local paths.",
                );
            }
            _ => {
                if !first {
                    out.pop();
                }
                continue;
            }
        }
        first = false;
    }
    out.push(']');
}

fn encode_picker(
    out: &mut String,
    browser: &mut Browser,
    action: u64,
    dialog: FileDialog,
    limit: Option<u32>,
) {
    if dialog.save_name.is_some() {
        encode_picker_error(
            out,
            action,
            "A browser cannot return a local destination path.",
        );
        return;
    }
    let accept = dialog
        .extensions
        .iter()
        .map(|extension| format!(".{extension}"))
        .collect::<Vec<_>>()
        .join(",");
    let multiple = dialog.multiple;
    if browser.begin_file_picker(action, dialog, limit) {
        write!(out, r#"["file-picker","{action}","#).unwrap();
        web::json_string(out, &accept);
        write!(out, ",{multiple}]").unwrap();
    } else {
        encode_picker_error(out, action, "A file picker is already open.");
    }
}

fn encode_picker_error(out: &mut String, action: u64, message: &str) {
    write!(out, r#"["file-picker-error","{action}","#).unwrap();
    web::json_string(out, message);
    out.push(']');
}
