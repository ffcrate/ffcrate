use super::*;

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
unsafe extern "C" fn ffcrate_host_drag_region(
    context: *mut c_void,
    id: u64,
    x: f32,
    y: f32,
) -> bool {
    let host = unsafe { &*context.cast::<RefCell<Session>>() };
    host.try_borrow().is_ok_and(|host| {
        host.windows.get(&id).is_some_and(|window| {
            let at = Point::new(x, y);
            #[cfg(debug_assertions)]
            if window.performance.contains(at) || window.diagnostics.intercepts(at) {
                return false;
            }
            window.ui.is_window_drag_region(at)
        })
    })
}

#[cfg(target_os = "windows")]
pub(super) unsafe fn host_window_hit(
    context: *mut c_void,
    id: u64,
    at: Point,
) -> Option<(bool, Option<WindowControl>)> {
    let host = unsafe { &*context.cast::<RefCell<Session>>() };
    let host = host.try_borrow().ok()?;
    let window = host.windows.get(&id)?;
    #[cfg(debug_assertions)]
    if window.developer.intercepts()
        || window.performance.contains(at)
        || window.diagnostics.intercepts(at)
    {
        return None;
    }
    window.ui.window_hit_at(at)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(super) unsafe fn host_cursor(context: *mut c_void, id: u64, at: Point) -> crate::Cursor {
    let Some(host) = (unsafe { context.cast::<RefCell<Session>>().as_ref() }) else {
        return crate::Cursor::Default;
    };
    host.try_borrow()
        .ok()
        .and_then(|host| {
            let window = host.windows.get(&id)?;
            #[cfg(debug_assertions)]
            if window.developer.intercepts() {
                return Some(if window.developer.pick_cursor(at) {
                    crate::Cursor::Crosshair
                } else {
                    crate::Cursor::Default
                });
            }
            #[cfg(debug_assertions)]
            if window.performance.contains(at) || window.diagnostics.intercepts(at) {
                return Some(crate::Cursor::Default);
            }
            Some(window.ui.cursor_at(at))
        })
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
unsafe extern "C" fn ffcrate_host_cursor(context: *mut c_void, id: u64, x: f32, y: f32) -> u8 {
    unsafe { host_cursor(context, id, Point::new(x, y)) as u8 }
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn ffcrate_host_uses_backdrop(context: *mut c_void, id: u64) -> bool {
    let host = unsafe { &*context.cast::<RefCell<Session>>() };
    host.try_borrow().is_ok_and(|host| {
        host.windows
            .get(&id)
            .is_some_and(|window| window.root.uses_backdrop() || window.ui.menu_uses_backdrop())
    })
}

#[cfg(any(
    target_os = "macos",
    target_os = "windows",
    target_os = "ios",
    target_os = "android"
))]
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ffcrate_host_canvas_color(
    context: *mut c_void,
    id: u64,
) -> crate::Color {
    let host = unsafe { context.cast::<RefCell<Session>>().as_ref() };
    let theme = host
        .and_then(|host| host.try_borrow().ok())
        .and_then(|host| {
            host.windows
                .get(&id)
                .and_then(|window| window.root.style.theme)
        })
        .unwrap_or_default();
    theme.palette().background
}

#[cfg(any(
    target_os = "macos",
    target_os = "windows",
    target_os = "ios",
    target_os = "android"
))]
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ffcrate_host_paint(
    context: *mut c_void,
    id: u64,
    handle: *mut c_void,
    width: f32,
    height: f32,
    viewport: *const NativeViewport,
) {
    let result = std::panic::catch_unwind(|| {
        let host = unsafe { &*context.cast::<RefCell<Session>>() };
        let Ok(mut session) = host.try_borrow_mut() else {
            return;
        };
        if let Some(metrics) = unsafe { viewport.as_ref() } {
            use crate::{
                DeviceOrientation, Dimensions, Extent, Insets, Orientation, Rotation, SafeArea,
                ScreenOrientation, ViewportSample,
            };
            let safe = Insets::new(metrics.top, metrics.right, metrics.bottom, metrics.left);
            let system = Insets::new(
                metrics.system_top,
                metrics.system_right,
                metrics.system_bottom,
                metrics.system_left,
            );
            let screen = Extent::new(metrics.screen_width, metrics.screen_height);
            let mut dimensions = Dimensions::new(Extent::new(width, height), metrics.scale)
                .with_safe_area_metrics(SafeArea::new(safe, system))
                .with_visible(Extent::new(metrics.visible_width, metrics.visible_height));
            if screen.width() > 0.0 && screen.height() > 0.0 {
                dimensions = dimensions.with_screen(screen);
            }
            #[cfg(any(target_os = "ios", target_os = "android"))]
            let device: DeviceOrientation = native::device_orientation();
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            let device = DeviceOrientation::Unknown;
            let orientation = Orientation {
                device,
                screen: ScreenOrientation::from_landscape(screen.landscape()),
                rotation: (metrics.rotation >= 0)
                    .then(|| Rotation::from_degrees(metrics.rotation))
                    .flatten(),
            };
            let sample = ViewportSample::new(dimensions, orientation);
            #[cfg(any(target_os = "ios", target_os = "android"))]
            let sample = sample.rotates_with_display({
                // Full-window surfaces rotate with the display. A split or
                // freeform window legitimately has a different aspect ratio.
                let swapped = (width - screen.height()).abs() <= 1.0
                    && (height - screen.width()).abs() <= 1.0;
                let matched = (width - screen.width()).abs() <= 1.0
                    && (height - screen.height()).abs() <= 1.0;
                matched || swapped
            });
            if session.model.publish_viewport(id, sample) {
                session.refresh_matching(&mut Vec::new(), |window| window == id);
            }
        }
        #[cfg(debug_assertions)]
        let mut drawn = None;
        let safe = session.model.safe_area(id).unwrap_or_default().insets();
        #[cfg(debug_assertions)]
        let Session {
            windows, profile, ..
        } = &mut *session;
        #[cfg(not(debug_assertions))]
        let windows = &mut session.windows;
        if let Some(window) = windows.get_mut(&id) {
            let mut canvas = native::NativeCanvas::new(handle);
            window.ui.set_toast_insets(safe.into());
            window.ui.set_keyboard_viewport(
                unsafe { viewport.as_ref() }
                    .filter(|metrics| metrics.keyboard_inset > 0.0)
                    .map(|metrics| (height - metrics.keyboard_inset).max(0.0)),
            );
            if let Some(metrics) = unsafe { viewport.as_ref() }
                && window.layout_scale != metrics.scale
            {
                window.layout_scale = metrics.scale;
                window.ui.invalidate_layout();
            }
            #[cfg(all(debug_assertions, any(target_os = "ios", target_os = "android")))]
            let inspector_padding = if window.view.route == profile::ROUTE {
                safe.into()
            } else {
                crate::Edges::default()
            };
            #[cfg(all(debug_assertions, not(any(target_os = "ios", target_os = "android"))))]
            let inspector_padding = crate::Edges::default();
            #[cfg(debug_assertions)]
            let draw_start = Instant::now();
            #[cfg(debug_assertions)]
            let (picking, touch_targets) = {
                let inspector = profile.as_ref().map(|profile| &profile.inspector);
                let picking =
                    inspector.is_some_and(|inspector| inspector.developer_mode(id).is_picking());
                let highlight = profile.as_ref().and_then(|profile| {
                    if picking || profile.window.is_some() {
                        profile
                            .inspector
                            .highlight()
                            .filter(|target| target.window == id)
                    } else {
                        None
                    }
                });
                window.ui.paint_inspected(
                    &window.root,
                    Size::new(width, height),
                    &mut canvas,
                    inspector_padding,
                    highlight,
                    picking,
                );
                (
                    picking,
                    inspector.is_some_and(|inspector| inspector.developer_touch_targets()),
                )
            };
            #[cfg(not(debug_assertions))]
            window
                .ui
                .paint_retained(&window.root, Size::new(width, height), &mut canvas);
            #[cfg(debug_assertions)]
            if window.view.route != profile::ROUTE {
                drawn = Some(window.ui.drawn());
                if let Some(profile) = profile.as_mut() {
                    profile.timing(crate::devtools::TracePhase::Draw, id, draw_start);
                }
                let overlay_start = Instant::now();
                let size = Size::new(width, height);
                let keyboard =
                    unsafe { viewport.as_ref() }.map_or(0.0, |metrics| metrics.keyboard_inset);
                let viewport = crate::Rect::new(0.0, 0.0, width, height).inset(safe.into());
                if picking && touch_targets {
                    window.ui.paint_touch_targets(
                        window.root.style.theme.unwrap_or_default(),
                        &mut canvas,
                    );
                }
                let overlay_painted = window.performance.paint(size, viewport, &mut canvas);
                let developer_painted = window.developer.paint(size, viewport, &mut canvas);
                let diagnostics_viewport = crate::Rect::new(
                    viewport.x,
                    viewport.y,
                    viewport.width,
                    viewport
                        .height
                        .min((height - keyboard - viewport.y).max(0.0)),
                );
                let diagnostics_painted = window.diagnostics.paint(
                    size,
                    diagnostics_viewport,
                    keyboard > 1.0,
                    &mut canvas,
                );
                if (overlay_painted || developer_painted || diagnostics_painted)
                    && let Some(profile) = profile.as_mut()
                {
                    profile.timing(crate::devtools::TracePhase::Overlay, id, overlay_start);
                }
            }
            if !window.presented {
                window.presented = true;
                window.commit_ready = true;
            }
            if let Some((target, select_all)) = window.focus_after_paint.take() {
                window.focus_redraw |= window.ui.focus_widget(target, select_all);
            }
            #[cfg(all(
                feature = "webview",
                any(target_os = "macos", target_os = "ios", target_os = "android")
            ))]
            webview::sync(context, id, &window.root, &window.ui);
            #[cfg(all(windows, feature = "webview2"))]
            native::stage_webviews(id, &window.root, &window.ui);
            #[cfg(windows)]
            native::place_gl(id, window.ui.video_frames());
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
            {
                #[repr(C)]
                struct VideoPlacement {
                    player: u64,
                    frame: crate::Rect,
                    clip: crate::Rect,
                }
                unsafe extern "C" {
                    fn ff_video_layout(window: u64, items: *const VideoPlacement, count: usize);
                }
                let frames: Vec<_> = window
                    .ui
                    .video_frames()
                    .map(|(player, frame, clip)| VideoPlacement {
                        player,
                        frame,
                        clip,
                    })
                    .collect();
                unsafe { ff_video_layout(id, frames.as_ptr(), frames.len()) };
            }
        }
        #[cfg(debug_assertions)]
        if let (Some(drawn), Some(profile)) = (drawn, &mut session.profile) {
            profile.inspector.presented(id, drawn);
        }
    });
    if let Err(_error) = result {
        eprintln!("FFCrate: scene draw panicked");
        #[cfg(debug_assertions)]
        unsafe {
            diagnostics::panicked(context, id, "Scene draw panicked", &_error)
        };
    }
}
