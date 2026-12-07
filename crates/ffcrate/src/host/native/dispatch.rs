use super::*;

impl Session {
    pub(super) fn native_event(
        &mut self,
        id: u64,
        event: NativeEvent,
        bytes: &[u8],
    ) -> Vec<Effect> {
        let mut effects = Vec::new();
        #[cfg(target_os = "windows")]
        if event.kind == WINDOW_PLACEMENT_CHANGED {
            use crate::WindowPlacement;
            let placement = if native::is_fullscreen(id) {
                WindowPlacement::Fullscreen
            } else if native::is_maximized(id) {
                WindowPlacement::Maximized
            } else {
                WindowPlacement::Restored
            };
            if self.windows.contains_key(&id) && self.model.set_window_placement(id, placement) {
                self.refresh_matching(&mut effects, |window| window == id);
            }
            return effects;
        }
        let now = self.started.elapsed().as_millis() as u64;
        #[cfg(debug_assertions)]
        if event.kind == 6
            && key(event.code) == Some(Key::F12)
            && self.debug_action(
                id,
                &Action::new(0, crate::devtools::TOGGLE, ActionKind::Press),
                &mut effects,
            )
        {
            return effects;
        }
        #[cfg(debug_assertions)]
        if let Some(profile) = &mut self.profile {
            if event.kind == 20 {
                profile.ui_tick(true);
                return effects;
            }
            if event.kind == 8 && event.flags & 1 != 0 {
                profile.ui_tick(cfg!(any(target_os = "ios", target_os = "android")));
            }
            if event.kind == 10 && cfg!(any(target_os = "ios", target_os = "android")) {
                profile.reset_callbacks();
            }
        }
        if event.kind == 18 {
            #[cfg(target_os = "windows")]
            if let (Some(config), Ok(url)) = (&self.links, std::str::from_utf8(bytes))
                && notifications::activation_url(url, config, self.notification_identity.as_deref())
            {
                return effects;
            }
            if let Some(config) = &self.links
                && let Ok(url) = std::str::from_utf8(bytes)
                && let Some(link) = config.parse(url)
                && self.incoming_links.len() < 32
            {
                self.incoming_links.push_back(link.as_str().into());
            }
            return effects;
        }
        if event.kind == 8 {
            #[cfg(feature = "cache")]
            {
                let revision = crate::assets::images::revision();
                if self.images_revision != revision {
                    self.images_revision = revision;
                    effects.extend(self.windows.keys().copied().map(Effect::Invalidate));
                }
            }
            let committed: Vec<_> = self
                .windows
                .iter_mut()
                .filter_map(|(&id, window)| {
                    let focus_changed = core::mem::take(&mut window.focus_redraw);
                    let pointer_moved = core::mem::take(&mut window.redraw_on_tick);
                    if focus_changed || pointer_moved {
                        effects.push(Effect::Invalidate(id));
                    }
                    core::mem::take(&mut window.commit_ready).then(|| window.view.clone())
                })
                .collect();
            for view in committed {
                #[cfg(debug_assertions)]
                if view.route == profile::ROUTE {
                    continue;
                }
                let mut commands = Vec::new();
                self.scene.commit(&self.model, &view, &mut commands);
                if !commands.is_empty() {
                    self.process(
                        view.window,
                        UiResponse::default(),
                        commands,
                        &mut effects,
                        false,
                    );
                }
            }
            for (origin, action) in self.jobs.poll().into_iter().chain(self.worklets.poll()) {
                #[cfg(debug_assertions)]
                self.report_async_failure(origin, &action);
                self.response(
                    origin,
                    UiResponse {
                        actions: vec![action],
                        ..Default::default()
                    },
                    &mut effects,
                );
            }
            for (window, callback, event) in notifications::poll() {
                let origin = if matches!(
                    &event,
                    crate::notifications::NotificationEvent::Activated(_)
                ) {
                    self.activate_home(&mut effects)
                } else if window == 0 {
                    self.home_window().unwrap_or(0)
                } else {
                    window
                };
                let mut action = Action::new(0, callback, ActionKind::Notification);
                action.value = event.encode();
                self.response(
                    origin,
                    UiResponse {
                        actions: vec![action],
                        ..Default::default()
                    },
                    &mut effects,
                );
            }
            for (window, callback, reply) in system::poll() {
                #[cfg(all(debug_assertions, feature = "agent"))]
                if self.agent_snapshot_result(callback, &reply) {
                    continue;
                }
                if self.windows.contains_key(&window) {
                    let mut action = Action::new(0, callback, ActionKind::System);
                    action.value = reply.encode();
                    self.response(
                        window,
                        UiResponse {
                            actions: vec![action],
                            ..Default::default()
                        },
                        &mut effects,
                    );
                }
            }
            while let Some(url) = self.incoming_links.pop_front() {
                let Some(config) = &self.links else {
                    break;
                };
                let mut action = Action::new(0, config.action(), ActionKind::DeepLink);
                action.value = url;
                let origin = self.activate_home(&mut effects);
                self.response(
                    origin,
                    UiResponse {
                        actions: vec![action],
                        ..UiResponse::default()
                    },
                    &mut effects,
                );
            }
            let views: Vec<_> = self
                .windows
                .values()
                .filter(|window| !cfg!(debug_assertions) || window.view.route != "ffcrate:devtools")
                .map(|window| window.view.clone())
                .collect();
            let dirty: Vec<_> = views
                .iter()
                .filter(|view| self.scene.take_invalidation(&self.model, view.window))
                .map(|view| view.window)
                .collect();
            if self.scene.refresh(&self.model, &views) || self.pending_refresh {
                self.refresh(&mut effects);
            } else if !dirty.is_empty() {
                self.refresh_matching(&mut effects, |id| dirty.contains(&id));
            }
            #[cfg(debug_assertions)]
            self.report_scene_refresh();
            let mut responses = Vec::with_capacity(self.windows.len());
            for (&id, window) in &mut self.windows {
                responses.push((id, window.ui.event(Event::Tick(now))));
                #[cfg(debug_assertions)]
                if let Some(response) = window.performance.tick(now) {
                    responses.push((id, response));
                }
                #[cfg(debug_assertions)]
                if let Some(response) = window.developer.tick(now) {
                    responses.push((id, response));
                }
                #[cfg(debug_assertions)]
                if let Some(response) = window.diagnostics.tick(now) {
                    responses.push((id, response));
                }
            }
            for (id, response) in responses {
                self.response(id, response, &mut effects);
            }
            #[cfg(debug_assertions)]
            if self.profile.as_mut().is_some_and(profile::Profile::sample) {
                if self.profile.as_ref().is_some_and(|profile| {
                    profile.window.is_some()
                        || profile.inline.is_some()
                        || profile.inspector.picking_element()
                }) {
                    self.capture_inspector();
                }
                self.refresh_inspector(&mut effects);
                self.refresh_performance(&mut effects);
            }
            #[cfg(debug_assertions)]
            self.refresh_diagnostics(&mut effects);
            #[cfg(all(debug_assertions, feature = "agent"))]
            self.poll_agent(&mut effects);
            return effects;
        }
        if event.kind == 9 {
            #[cfg(feature = "release-diagnostics")]
            if let Some(recorder) = &self.release_diagnostics {
                recorder.record(crate::release_diagnostics::Event::CloseWindow(id));
            }
            system::close(id);
            self.worklets.close_window(id);
            if let Some(window) = self.windows.remove(&id) {
                self.model.3.remove(id);
                #[cfg(debug_assertions)]
                let inspector_window = window.view.route == profile::ROUTE;
                #[cfg(not(debug_assertions))]
                let inspector_window = false;
                if !inspector_window {
                    self.scene.unmount(&self.model, &window.view);
                }
                #[cfg(target_os = "windows")]
                self.model
                    .set_window_placement(id, crate::WindowPlacement::Restored);
            }
            #[cfg(debug_assertions)]
            if let Some(profile) = &mut self.profile {
                if profile.window == Some(id) {
                    if let Some(highlight) = profile.inspector.highlight() {
                        effects.push(Effect::Invalidate(highlight.window));
                    }
                    profile.inspector.hover(None);
                    profile.window = None;
                    if let Some(window) = profile.inspector.picking_window() {
                        profile.inspector.dismiss_dev_menu(window);
                        effects.push(Effect::Invalidate(window));
                    }
                }
                if profile.inline == Some(id) {
                    profile.inline = None;
                }
                profile.inspector.remove_window(id);
            }
            #[cfg(debug_assertions)]
            self.refresh_inspector(&mut effects);
            if self.extra_window == Some(id) {
                self.extra_window = None;
            }
            return effects;
        }
        if event.kind == 16 {
            effects.extend(self.toggle_extra());
            return effects;
        }
        if event.kind == 17 {
            if let Some(spec) = self.home.clone() {
                effects.push(self.show(spec));
            } else if self.extra_window.is_none() {
                effects.extend(self.toggle_extra());
            }
            return effects;
        }
        let Some(window) = self.windows.get_mut(&id) else {
            return effects;
        };
        let position = Point::new(event.x, event.y);
        if event.kind == 22 {
            let response = window.ui.pointer_left(position);
            #[cfg(debug_assertions)]
            if let Some(profile) = &mut self.profile
                && profile.window == Some(id)
            {
                let before = profile.inspector.highlight().map(|target| target.window);
                if profile.inspector.hover(None) {
                    effects.extend(before.map(Effect::Invalidate));
                }
            }
            self.response(id, response, &mut effects);
            return effects;
        }
        #[cfg(debug_assertions)]
        let track_hover = matches!(event.kind, 1..=5 | 10).then_some(matches!(event.kind, 1..=3));
        let event =
            match event.kind {
                1..=4 => {
                    let phase = match event.kind {
                        1 => PointerPhase::Down,
                        2 => PointerPhase::Move,
                        3 => PointerPhase::Up,
                        _ => PointerPhase::Cancel,
                    };
                    let timestamp = now.saturating_sub(event.a.max(0.0) as u64);
                    Event::Pointer(PointerEvent::new(event.code, phase, position, timestamp))
                }
                5 if event.flags & 1 != 0 && event.b != 0.0 => {
                    let mut gesture = crate::GestureEvent::new(
                        crate::Gesture::WHEEL_ZOOM,
                        crate::GesturePhase::Changed,
                        position,
                    );
                    gesture.delta = Point::new(event.a, event.b);
                    Event::TrackpadGesture(gesture)
                }
                5 => Event::Wheel {
                    position,
                    dx: event.a,
                    dy: event.b,
                },
                6 => {
                    let Some(key) = key(event.code) else {
                        return effects;
                    };
                    if key == Key::F11 {
                        return vec![Effect::ToggleFullscreen(id)];
                    }
                    Event::Key {
                        key,
                        modifiers: Modifiers {
                            shift: event.flags & 1 != 0,
                            shortcut: event.flags & 2 != 0,
                        },
                    }
                }
                7 => Event::Text(String::from_utf8_lossy(bytes).into_owned()),
                10 => Event::Blur,
                21 => Event::Focus,
                11 | 19 => {
                    let phase = match event.flags {
                        1 => crate::GesturePhase::Began,
                        2 => crate::GesturePhase::Ended,
                        3 => crate::GesturePhase::Cancelled,
                        _ => crate::GesturePhase::Changed,
                    };
                    let mut gesture = crate::GestureEvent::new(
                        if event.kind == 11 {
                            crate::Gesture::PINCH
                        } else {
                            crate::Gesture::ROTATION
                        },
                        phase,
                        position,
                    );
                    if event.kind == 11 {
                        gesture.scale = event.a;
                    } else {
                        gesture.rotation = event.a;
                    }
                    gesture.pointers = 2;
                    Event::TrackpadGesture(gesture)
                }
                12 => {
                    if window.ui.focused_rich()
                        && let Some((stamp, document)) = &self.clipboard
                        && *stamp == native::clipboard_stamp()
                    {
                        Event::Paste(document.clone())
                    } else {
                        Event::Text(String::from_utf8_lossy(bytes).into_owned())
                    }
                }
                13 if window.ui.focused_rich() => {
                    let Some(path) = self.clipboard_assets.store(bytes, event.code) else {
                        return effects;
                    };
                    Event::Paste(RichDocument::new().image(
                        InlineImage::new(path, Size::new(114.0, 72.0)).alt("Clipboard image"),
                    ))
                }
                14 => Event::ContextMenu(position),
                _ => return effects,
            };
        #[cfg(debug_assertions)]
        if let Some(response) = window.diagnostics.event(&event) {
            self.response(id, response, &mut effects);
            return effects;
        }
        #[cfg(debug_assertions)]
        if let Some(input) = window.developer.event(&event) {
            self.developer_input(id, input, &mut effects);
            return effects;
        }
        #[cfg(debug_assertions)]
        if let Some(response) = window.performance.event(&event) {
            self.response(id, response, &mut effects);
            return effects;
        }
        let moving =
            matches!(&event, Event::Pointer(pointer) if pointer.phase == PointerPhase::Move);
        let response = window.ui.event(event);
        #[cfg(debug_assertions)]
        if let Some(track) = track_hover
            && let Some(profile) = &mut self.profile
            && profile.window == Some(id)
        {
            let before = profile.inspector.highlight().map(|target| target.window);
            let action = if track {
                window.ui.hovered_action()
            } else {
                None
            };
            if profile.inspector.hover(action) {
                let after = profile.inspector.highlight().map(|target| target.window);
                effects.extend(before.or(after).map(Effect::Invalidate));
            }
        }
        let hover_transition = response.actions.iter().any(|action| {
            action.gesture.is_some_and(|gesture| {
                gesture.gesture == crate::Gesture::HOVER
                    && matches!(
                        gesture.phase,
                        crate::GesturePhase::Began | crate::GesturePhase::Ended
                    )
            })
        });
        if moving && !hover_transition {
            // Deliver every pointer update, but lay out the resulting view once per native tick.
            self.process(id, response, Vec::new(), &mut effects, true);
        } else {
            self.response(id, response, &mut effects);
        }
        effects
    }
}

fn key(code: u32) -> Option<Key> {
    const KEYS: &[Key] = &[
        Key::Tab,
        Key::Enter,
        Key::Escape,
        Key::Space,
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::Home,
        Key::End,
        Key::Backspace,
        Key::Delete,
        Key::A,
        Key::C,
        Key::V,
        Key::X,
        Key::F11,
        Key::Z,
        Key::Y,
        Key::PageUp,
        Key::PageDown,
        Key::F12,
    ];
    code.checked_sub(1)
        .and_then(|index| KEYS.get(index as usize).copied())
}

// The platform sends callbacks synchronously on the UI thread. The RefCell
// borrow ends before issuing native calls that can dispatch another callback.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ffcrate_host_event(
    context: *mut c_void,
    id: u64,
    event: NativeEvent,
    bytes: *const u8,
    len: usize,
) {
    let result = std::panic::catch_unwind(|| {
        let host = unsafe { &*context.cast::<RefCell<Session>>() };
        let bytes = if len == 0 || bytes.is_null() {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(bytes, len) }
        };
        let effects = {
            let Ok(mut session) = host.try_borrow_mut() else {
                return;
            };
            #[cfg(debug_assertions)]
            let pointer_start = (1..=4).contains(&event.kind).then(Instant::now);
            let effects = session.native_event(id, event, bytes);
            #[cfg(debug_assertions)]
            if let (Some(start), Some(profile)) = (pointer_start, &mut session.profile) {
                profile.timing(crate::devtools::TracePhase::Input, id, start);
            }
            effects
        };
        apply_effects(context, host, effects);
    });
    if let Err(_error) = result {
        eprintln!("FFCrate: scene event panicked");
        #[cfg(debug_assertions)]
        unsafe {
            diagnostics::panicked(context, id, "Scene event panicked", &_error)
        };
    }
}

pub(super) fn document_result(
    host: &RefCell<Session>,
    window: u64,
    action: u64,
    result: Result<Vec<String>, String>,
) -> Vec<Effect> {
    let mut session = host.borrow_mut();
    if !session.windows.contains_key(&window) {
        return Vec::new();
    }
    let mut action = Action::new(0, action, ActionKind::FilesSelected);
    let result = result.and_then(|files| {
        let Some(dialog) = session
            .windows
            .get(&window)
            .and_then(|window| window.ui.file_dialog(0, action.id))
        else {
            return Ok(files);
        };
        if files.is_empty() {
            return Ok(files);
        }
        let selected: Vec<_> = files
            .into_iter()
            .map(crate::SelectedFile::local)
            .filter(|file| crate::widgets::file_drop::accepts(&dialog, file))
            .take(if dialog.multiple {
                crate::widgets::file_drop::MAX_DROPPED_FILES
            } else {
                1
            })
            .map(|file| file.source)
            .collect();
        if selected.is_empty() {
            Err("No files match the supported extensions.".into())
        } else {
            Ok(selected)
        }
    });
    match result {
        Ok(files) if files.is_empty() => action.kind = ActionKind::FilesCancelled,
        Ok(files) => action.files = files,
        Err(error) => {
            action.kind = ActionKind::TaskFailed;
            action.value = error;
        }
    }
    let mut effects = Vec::new();
    session.response(
        window,
        UiResponse {
            actions: vec![action],
            ..Default::default()
        },
        &mut effects,
    );
    effects
}

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
unsafe extern "C" fn ffcrate_host_file_hover(
    context: *mut c_void,
    id: u64,
    x: f32,
    y: f32,
    inside: bool,
) -> u8 {
    let host = unsafe { &*context.cast::<RefCell<Session>>() };
    host.try_borrow_mut()
        .ok()
        .and_then(|mut session| {
            let window = session.windows.get_mut(&id)?;
            let (accept, redraw) = window.ui.track_file_drag(inside.then(|| Point::new(x, y)));
            Some(u8::from(accept) | u8::from(redraw) << 1)
        })
        .unwrap_or_default()
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(super) fn native_file_drop(
    context: *mut c_void,
    id: u64,
    position: Point,
    files: Vec<String>,
) -> bool {
    let result = std::panic::catch_unwind(|| {
        let host = unsafe { &*context.cast::<RefCell<Session>>() };
        let mut effects = Vec::new();
        let accepted = {
            let Ok(mut session) = host.try_borrow_mut() else {
                return false;
            };
            let Some(window) = session.windows.get_mut(&id) else {
                return false;
            };
            let response = window.ui.event(Event::FilesDropped {
                position,
                files: files
                    .into_iter()
                    .filter(|path| Path::new(path).is_file())
                    .collect(),
            });
            let accepted = !response.actions.is_empty();
            session.response(id, response, &mut effects);
            accepted
        };
        apply_effects(context, host, effects);
        accepted
    });
    #[cfg(debug_assertions)]
    if let Err(error) = &result {
        unsafe { diagnostics::panicked(context, id, "File drop callback panicked", error) };
    }
    result.unwrap_or(false)
}

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
unsafe extern "C" fn ffcrate_host_drop_files(
    context: *mut c_void,
    id: u64,
    x: f32,
    y: f32,
    bytes: *const u8,
    len: usize,
) -> bool {
    if bytes.is_null() || len == 0 || len > 1024 * 1024 {
        return false;
    }
    let data = unsafe { core::slice::from_raw_parts(bytes, len) };
    let files = data
        .split(|&byte| byte == 0)
        .filter(|path| !path.is_empty())
        .filter_map(|path| std::str::from_utf8(path).ok().map(str::to_owned))
        .take(crate::widgets::file_drop::MAX_DROPPED_FILES)
        .collect();
    native_file_drop(context, id, Point::new(x, y), files)
}

pub(super) fn apply_effects(context: *mut c_void, host: &RefCell<Session>, effects: Vec<Effect>) {
    let mut effects = VecDeque::from(effects);
    while let Some(effect) = effects.pop_front() {
        match effect {
            Effect::Open(id, spec) => {
                if let Err(error) = native::open(context, id, &spec) {
                    let mut session = host.borrow_mut();
                    session.windows.remove(&id);
                    #[cfg(target_os = "windows")]
                    session
                        .model
                        .set_window_placement(id, crate::WindowPlacement::Restored);
                    eprintln!("FFCrate: {error}");
                }
            }
            Effect::ShowExtra(id, spec) => {
                if let Err(error) = native::show_extra(context, id, &spec) {
                    let mut session = host.borrow_mut();
                    session.windows.remove(&id);
                    #[cfg(target_os = "windows")]
                    session
                        .model
                        .set_window_placement(id, crate::WindowPlacement::Restored);
                    session.extra_window = None;
                    eprintln!("FFCrate: {error}");
                }
            }
            Effect::Focus(id) => native::focus(id),
            Effect::Close(id) => {
                system::close(id);
                native::close(id);
            }
            Effect::ToggleFullscreen(id) => native::toggle_fullscreen(id),
            Effect::ToggleMaximized(id) => native::toggle_maximized(id),
            Effect::Minimize(id) => native::minimize(id),
            Effect::Quit => native::quit(),
            Effect::Invalidate(id) => native::invalidate(id),
            #[cfg(all(
                debug_assertions,
                feature = "agent",
                any(target_os = "ios", target_os = "android")
            ))]
            Effect::AgentKeyboard(id, show) => native::agent_keyboard(id, show),
            #[cfg(all(debug_assertions, feature = "agent"))]
            Effect::AgentSnapshot(id, request) => system::dispatch(id, request),
            Effect::Notification(window, request) => {
                let session = host.borrow();
                notifications::dispatch(
                    window,
                    request,
                    session.notification_identity.as_deref(),
                    session.links.as_ref(),
                );
            }
            Effect::System(window, request) => {
                if request.operation() == crate::system::Operation::Snapshot {
                    let frame = request
                        .fields()
                        .first()
                        .and_then(|key| key.parse().ok())
                        .and_then(|key| {
                            host.borrow()
                                .windows
                                .get(&window)
                                .and_then(|entry| entry.ui.component_bounds(key))
                        });
                    if let Some(frame) = frame {
                        system::dispatch(
                            window,
                            crate::system::Request::new(
                                request.action,
                                request.operation(),
                                [frame.x, frame.y, frame.width, frame.height]
                                    .map(|value| value.to_string())
                                    .to_vec(),
                            ),
                        );
                    } else {
                        system::finish(
                            window,
                            request.action,
                            crate::system::Reply::error(
                                crate::system::Status::Failed,
                                "The component is not visible",
                            ),
                        );
                    }
                } else {
                    system::dispatch(window, request);
                }
            }
            Effect::OpenBrowser(url) => {
                if let Err(error) = native::open_browser(&url) {
                    eprintln!("FFCrate: {error}");
                }
            }
            Effect::Clipboard(text, document) => {
                let stamp = native::clipboard(&text);
                host.borrow_mut().clipboard = stamp.zip(document);
            }
            #[cfg(debug_assertions)]
            Effect::CopyTrace { text, saved_path } => {
                let copied = native::clipboard(&text).is_some();
                let mut session = host.borrow_mut();
                session.clipboard = None;
                if let Some(profile) = &mut session.profile {
                    let notice = match (saved_path, copied) {
                        (Some(path), true) => format!(
                            "Path copied · {}",
                            path.file_name()
                                .unwrap_or(path.as_os_str())
                                .to_string_lossy()
                        ),
                        (Some(path), false) => {
                            format!("Saved {}. Clipboard unavailable.", path.display())
                        }
                        (None, true) => "Trace JSON copied".into(),
                        (None, false) => "Clipboard unavailable. Save the trace as a file.".into(),
                    };
                    profile.inspector.trace_notice(notice);
                    let mut updates = Vec::new();
                    session.refresh_inspector(&mut updates);
                    session.refresh_performance(&mut updates);
                    effects.extend(updates);
                }
            }
            Effect::Paste(id, rich) => native::paste(context, id, rich),
            Effect::ChooseFiles(window, action, dialog) => {
                #[cfg(any(target_os = "ios", target_os = "android"))]
                let result = native::choose_files(window, action, &dialog);
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                let result = native::choose_files(window, &dialog);
                #[cfg(any(target_os = "ios", target_os = "android"))]
                if dialog.save_name.is_none() && result.as_ref().is_ok_and(Vec::is_empty) {
                    continue;
                }
                effects.extend(document_result(host, window, action, result));
            }
            Effect::ChooseDirectory {
                window,
                action,
                title,
                initial_directory,
            } => {
                #[cfg(any(target_os = "macos", target_os = "windows"))]
                let result = native::choose_directory(window, &title, initial_directory.as_deref());
                #[cfg(not(any(target_os = "macos", target_os = "windows")))]
                let result = {
                    drop((title, initial_directory));
                    Err("Native folder selection is unavailable on this platform.".into())
                };
                effects.extend(document_result(host, window, action, result));
            }
            Effect::ChoosePhotos(window, action, picker) => {
                #[cfg(any(target_os = "ios", target_os = "android"))]
                let result = match native::choose_photos(window, action, &picker) {
                    Ok(()) => continue,
                    Err(error) => Err(error),
                };
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                let result =
                    native::choose_files(window, &picker.file_dialog()).and_then(|files| {
                        if files.len() <= picker.limit as usize {
                            Ok(files)
                        } else {
                            Err(format!("Select at most {} files", picker.limit))
                        }
                    });
                effects.extend(document_result(host, window, action, result));
            }
            Effect::ExportDocuments(window, action, paths) => {
                #[cfg(any(target_os = "ios", target_os = "android"))]
                let result = match native::export_documents(window, action, &paths) {
                    Ok(()) => continue,
                    Err(error) => Err(error),
                };
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                let result = Ok(paths);
                effects.extend(document_result(host, window, action, result));
            }
        }
    }
}
