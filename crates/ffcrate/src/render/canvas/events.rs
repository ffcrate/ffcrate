use super::*;

impl Ui {
    pub fn event(&mut self, event: Event) -> UiResponse {
        let mut response = self.route_event(event);
        self.flush_hover_updates(&mut response);
        response
    }

    fn route_event(&mut self, event: Event) -> UiResponse {
        // A hold may replace a tick with an open event. Retain its time for the transition.
        if let Event::Tick(now) = event
            && self.menu_hold.is_some_and(|hold| hold.due <= now)
        {
            self.now = self.now.max(now);
        }
        let event = self.context_gesture(event);
        let mut response = UiResponse::default();
        if let Event::FilesDropped { position, files } = event {
            response.redraw = self.track_file_drag(None).1;
            if let Some(hit) = self.file_drop_hit(position)
                && let Some(dialog) = &hit.file_drop
                && !files.is_empty()
            {
                let mut action = Action::new(hit.key, hit.action, ActionKind::FilesSelected);
                action.position = position;
                let limit = if dialog.multiple {
                    crate::widgets::file_drop::MAX_DROPPED_FILES
                } else {
                    1
                };
                action.files = files
                    .into_iter()
                    .map(crate::SelectedFile::local)
                    .filter(|file| crate::widgets::file_drop::accepts(dialog, file))
                    .take(limit)
                    .map(|file| file.source)
                    .collect();
                if action.files.is_empty() {
                    action.kind = ActionKind::TaskFailed;
                    action.value = "No files match the supported extensions.".into();
                }
                response.actions.push(action);
            }
            return response;
        }
        match event {
            Event::Tick(now) => {
                response.actions.append(&mut self.lifecycle.events);
                let pointer = if cfg!(any(target_os = "ios", target_os = "android")) {
                    self.capture.as_ref().map(|capture| capture.last)
                } else {
                    self.pointer
                };
                response.redraw |= self.toast_timers.tick(
                    now,
                    pointer,
                    self.focus,
                    self.layers.focus_floor() != 0,
                    &mut response.actions,
                );
            }
            Event::Focus => self.toast_timers.focus(true),
            Event::Blur => self.toast_timers.focus(false),
            _ => {}
        }
        if let Event::ContextMenu(position) = event {
            self.sortable.cancel();
            self.scrollbar_drag = None;
            if let Some(mut capture) = self.capture.take()
                && let Some(cancel) = capture.detector.cancel()
            {
                emit(&capture.hit, cancel, &mut response);
            }
            let hit = self.context_menu_at(position);
            if let Some((target, menu, _)) = hit
                && menu.open != 0
            {
                let mut action = Action::new(target, menu.open, ActionKind::MenuSelect);
                action.position = position;
                response.actions.push(action);
                self.menu = None;
                response.redraw = true;
                return response;
            }
            let next = hit.map(|(target, menu, theme)| {
                menu::State::new(
                    target,
                    position,
                    menu.clone(),
                    theme,
                    self.now,
                    self.visuals.animations.reduced,
                )
            });
            if next.is_none() && self.menu.is_some() {
                return self.finish_menu(response, true, None);
            }
            self.menu = next;
            response.redraw = true;
            return response;
        }
        if let Event::Tick(now) = event
            && self.menu.as_ref().is_some_and(|menu| menu.closed(now))
        {
            self.menu = None;
            response.redraw = true;
        }
        if let Some(menu) = &mut self.menu {
            if menu.closing() && !matches!(event, Event::Tick(_)) {
                return response;
            }
            let mut close = false;
            let action = match event {
                Event::Pointer(pointer) => {
                    self.now = self.now.max(pointer.milliseconds);
                    match pointer.phase {
                        PointerPhase::Move => {
                            response.redraw = menu.moved(pointer.position, pointer.milliseconds)
                        }
                        PointerPhase::Down => close = !menu.down(pointer.position),
                        PointerPhase::Up => {
                            let action = menu.up(pointer.position);
                            response.redraw = true;
                            close = action.is_some();
                            return self.finish_menu(response, close, action);
                        }
                        PointerPhase::Cancel => close = true,
                    }
                    None
                }
                Event::Key {
                    key: Key::Escape, ..
                }
                | Event::Blur => {
                    close = true;
                    None
                }
                Event::Key { key, .. } => {
                    let action = menu.key(key);
                    close = action.is_some();
                    response.redraw = true;
                    action
                }
                Event::Wheel { position, dx, dy } => {
                    response.redraw =
                        menu.preview_wheel(position, dx, dy) || menu.wheel(position, dy);
                    None
                }
                Event::Tick(now) => {
                    let previous = self.now;
                    self.now = now;
                    let animating = self.keyboard.needs_repaint()
                        || !self.ripples.is_empty()
                        || self.visuals.animations.active
                        || self.layout_cache.disclosures.active
                        || self.lifecycle.active
                        || self.heroes.active()
                        || self.skeleton_visible
                        || self.shaders.needs_frame();
                    self.ripples
                        .retain(|_, ripple| now.saturating_sub(ripple.started) < RIPPLE_MS);
                    response.redraw |= menu.tick(now) || menu.animating(previous) || animating;
                    None
                }
                _ => None,
            };
            return self.finish_menu(response, close, action);
        }
        if self.handle_layer_event(&event, &mut response) {
            return response;
        }
        match event {
            Event::Pointer(event) => self.pointer_event(event, &mut response),
            Event::Wheel { position, dx, dy } => {
                let mut gesture =
                    GestureEvent::new(Gesture::WHEEL, GesturePhase::Changed, position);
                gesture.delta = Point::new(dx, dy);
                self.trackpad(gesture, &mut response);
                response.redraw = self.wheel(position, gesture.delta);
            }
            Event::Magnify { position, scale } => {
                let mut event = GestureEvent::new(Gesture::PINCH, GesturePhase::Changed, position);
                event.scale = scale;
                self.trackpad(event, &mut response);
            }
            Event::TrackpadGesture(event) => {
                self.trackpad(event, &mut response);
                if event.gesture == Gesture::WHEEL_ZOOM && response.actions.is_empty() {
                    // An unhandled Control-wheel still behaves like an ordinary scroll.
                    return self.event(Event::Wheel {
                        position: event.position,
                        dx: event.delta.x,
                        dy: event.delta.y,
                    });
                }
            }
            Event::Key { key, modifiers } => {
                if !self.sort_key(key, modifiers, &mut response) {
                    self.key_event(key, modifiers, &mut response);
                }
            }
            Event::Paste(document) => {
                if let Some(hit) = self.focused_edit().filter(|hit| !hit.read_only) {
                    let edit = self.edits.get_mut(&hit.key).unwrap();
                    if edit.document().is_some() {
                        if edit.apply(RichCommand::Insert(document)) {
                            self.editor_changed(&hit, &mut response);
                        }
                    } else {
                        return self.event(Event::Text(document.plain_text()));
                    }
                }
            }
            Event::Text(text) => {
                if let Some(hit) = self.focused_edit().filter(|hit| !hit.read_only) {
                    let edit = self.edits.get_mut(&hit.key).unwrap();
                    let rich = edit.document().is_some();
                    let multiline = hit.kind == NodeKind::TextArea;
                    let text: String = text
                        .replace("\r\n", "\n")
                        .chars()
                        .filter(|ch| {
                            !ch.is_control()
                                || ((rich || multiline) && (*ch == '\n' || *ch == '\t'))
                                || (rich && *ch == '\r')
                        })
                        .collect();
                    if !text.is_empty() {
                        edit.replace(&text);
                        self.editor_changed(&hit, &mut response);
                    }
                }
            }
            Event::Tick(now) => {
                let before = self.now;
                self.now = now;
                response.actions.append(&mut self.scroll_end_events);
                response
                    .actions
                    .extend(core::mem::take(&mut self.feed_events).into_values());
                let layers_changed = self.layers.tick(now);
                response.redraw |= self.tick_sort_scroll(now.saturating_sub(before));
                response.redraw |= self.tick_scrolling(before, now)
                    || self.sortable.needs_frame
                    || self.keyboard.needs_repaint()
                    || !self.ripples.is_empty()
                    || self.visuals.animations.active
                    || self.layout_cache.disclosures.active
                    || self.lifecycle.active
                    || self.heroes.active()
                    || self.skeleton_visible
                    || self.shaders.needs_frame()
                    || layers_changed
                    || (before / 560 != now / 560 && self.focused_edit_hit().is_some());
                self.ripples
                    .retain(|_, ripple| now.saturating_sub(ripple.started) < RIPPLE_MS);
                let inside = self
                    .capture
                    .as_ref()
                    .is_some_and(|capture| self.capture_contains(capture, capture.last));
                if let Some(capture) = &mut self.capture {
                    if let Some(gesture) = capture.detector.tick(now, inside) {
                        emit(&capture.hit, gesture, &mut response);
                        response.redraw = true;
                    }
                }
                let mut expired_taps = Vec::new();
                self.pending_taps.retain(|_, (hit, detector)| {
                    if let Some(gesture) = detector.tick(now, true) {
                        expired_taps.push((hit.clone(), gesture));
                    }
                    detector.waiting_for_tap()
                });
                for (hit, gesture) in expired_taps {
                    if self.pointer_target_visible(hit.key, gesture.position) {
                        emit(&hit, gesture, &mut response);
                    }
                }
            }
            Event::Focus => {}
            Event::FilesDropped { .. } => {
                unreachable!("file drops are handled before pointer events")
            }
            Event::Blur => {
                response.redraw |= self.sortable.cancel();
                self.file_hover = None;
                self.file_pointer = None;
                self.scrollbar_drag = None;
                self.scrollbar_hover = None;
                self.stop_scrolling();
                for position in self.scroll.values_mut() {
                    position.schedule_snap(self.now);
                }
                if let Some(mut capture) = self.capture.take() {
                    raw_pointer(
                        &capture.hit,
                        PointerEvent::new(
                            capture.pointer,
                            PointerPhase::Cancel,
                            capture.last,
                            self.now,
                        ),
                        &mut response,
                    );
                    for gesture in capture.detector.cancel_all() {
                        emit(&capture.hit, gesture, &mut response);
                    }
                }
                self.pending_taps.clear();
                self.end_hover(self.pointer.unwrap_or_default(), &mut response);
                response.redraw = true;
            }
            Event::ContextMenu(_) => unreachable!(),
        }
        response
    }

    fn context_menu_at(&self, position: Point) -> Option<(u64, &crate::ContextMenu, crate::Theme)> {
        self.hits[self.pointer_floor(position)..]
            .iter()
            .rev()
            .filter(|hit| hit.contains(position))
            .find_map(|hit| {
                hit.context_menu
                    .as_ref()
                    .map(|(menu, theme)| (hit.key, menu, *theme))
            })
            .filter(|(_, menu, _)| !menu.is_empty())
    }

    fn context_gesture(&mut self, event: Event) -> Event {
        match event {
            Event::Pointer(pointer) if self.menu.is_none() => match pointer.phase {
                PointerPhase::Down if self.menu_hold.is_none() => {
                    self.menu_hold = self
                        .context_menu_at(pointer.position)
                        .and_then(|(_, menu, _)| {
                            menu.preview
                                .as_ref()
                                .map(|preview| preview.hold_ms)
                                .or(cfg!(any(target_os = "ios", target_os = "android"))
                                    .then_some(550))
                        })
                        .map(|hold_ms| menu::Hold {
                            pointer: pointer.id,
                            start: pointer.position,
                            due: pointer.milliseconds.saturating_add(u64::from(hold_ms)),
                        });
                }
                PointerPhase::Move
                    if self.menu_hold.is_some_and(|hold| {
                        hold.pointer == pointer.id && hold.start.distance(pointer.position) <= 8.0
                    }) => {}
                _ => self.menu_hold = None,
            },
            Event::Tick(now) if self.menu_hold.is_some_and(|hold| hold.due <= now) => {
                if let Some(hold) = self.menu_hold.take() {
                    return Event::ContextMenu(hold.start);
                }
            }
            Event::Blur | Event::ContextMenu(_) | Event::Wheel { .. } => self.menu_hold = None,
            _ => {}
        }
        event
    }

    #[cfg(all(
        feature = "desktop",
        any(target_os = "macos", target_os = "ios", target_os = "android")
    ))]
    pub(crate) fn menu_uses_backdrop(&self) -> bool {
        self.menu.as_ref().is_some_and(menu::State::uses_backdrop)
    }

    fn finish_menu(
        &mut self,
        mut response: UiResponse,
        close: bool,
        action: Option<Action>,
    ) -> UiResponse {
        if close {
            if !self.menu.as_mut().is_some_and(|menu| menu.close(self.now)) {
                self.menu = None;
            }
            self.pointer = None;
            response.redraw = true;
        }
        response.actions.extend(action);
        response
    }

    fn pointer_event(&mut self, event: PointerEvent, response: &mut UiResponse) {
        let old_position = self.pointer;
        let previous_hover = self
            .pointer
            .and_then(|point| self.hit_at(point).map(|hit| hit.key));
        let previous_floor = old_position.map_or(0, |point| self.hover_order_at(point));
        self.pointer = (event.phase != PointerPhase::Cancel).then_some(event.position);
        self.now = self.now.max(event.milliseconds);
        if event.phase == PointerPhase::Down
            && self.capture.is_none()
            && self.scrollbar_drag.is_none()
            && !self.sortable.grabbing()
        {
            self.activate_pointer_surface(event, response);
        }
        if self.sort_pointer(event, response) {
            return;
        }
        if self.scrollbar_pointer(event, response) {
            return;
        }
        let hit = self.hit_at(event.position).cloned();
        if matches!(event.phase, PointerPhase::Move | PointerPhase::Cancel) {
            self.hover_tracking = event.phase == PointerPhase::Move;
            self.hover(event, response);
        }
        response.redraw |= previous_hover != hit.as_ref().map(|hit| hit.key)
            || event.phase != PointerPhase::Move
            || previous_floor != self.hover_order_at(event.position)
            || self
                .layers
                .anchor_hover_changed(old_position, event.position)
            || self.visuals.hover_areas.values().any(|area| {
                old_position.is_some_and(|old| area.bounds.contains(old))
                    != area.bounds.contains(event.position)
            });
        if event.phase == PointerPhase::Down {
            if let Some(capture) = self.capture.as_mut() {
                raw_pointer(&capture.hit, event, response);
                if capture.scrolling.is_none() {
                    let inside = capture.hit.contains(event.position);
                    for gesture in capture.detector.pointer(event, inside) {
                        emit(&capture.hit, gesture, response);
                    }
                }
                return;
            }
            let scroll_allowed = self.scroll_region_at(event.position).is_none_or(|region| {
                self.hits[region.start..]
                    .iter()
                    .rev()
                    .any(|hit| !hit.passive_hover && hit.contains(event.position))
            });
            let caught = hit
                .as_ref()
                .filter(|_| scroll_allowed)
                .and_then(|hit| self.scroll_target(hit))
                .filter(|key| {
                    self.scroll
                        .get_mut(key)
                        .is_some_and(|position| position.catch(self.now))
                });
            if caught.is_none()
                && !hit.as_ref().is_some_and(|hit| {
                    matches!(
                        hit.semantic,
                        crate::Semantic::ListBox { .. } | crate::Semantic::ListOption { .. }
                    ) || self.keyboard_keeps_focus(hit)
                })
            {
                self.focus = hit.as_ref().filter(|hit| hit.focusable).map(|hit| hit.key);
            }
            if let Some(hit) = hit {
                if caught.is_none()
                    && hit.ripple
                    && hit.kind == NodeKind::Pressable
                    && !self.visuals.animations.reduced
                {
                    self.ripples.insert(
                        hit.key,
                        Ripple {
                            origin: event.position.delta(Point::new(hit.area.x, hit.area.y)),
                            started: self.now,
                        },
                    );
                }
                if caught.is_none() && matches!(hit.kind, NodeKind::Input | NodeKind::TextArea) {
                    let edit = self.edits.get_mut(&hit.key).unwrap();
                    if let Some((_, range)) = hit
                        .images
                        .iter()
                        .find(|(rect, _)| rect.contains(event.position))
                    {
                        edit.step(range.start, false);
                        edit.step(range.end, true);
                    } else if let Some(position) = hit.text_position(event.position) {
                        edit.step(position, false);
                    }
                    selected(&hit, edit, response);
                }
                raw_pointer(&hit, event, response);
                let config = hit.gesture_config.unwrap_or_else(|| {
                    let mut config = GestureConfig::default();
                    if hit.kind == NodeKind::Pressable {
                        config.tap_max_ms = u64::MAX;
                    }
                    config
                });
                let mut detector = self.pending_taps.remove(&hit.key).map_or_else(
                    || GestureDetector::configured(hit.gestures, config),
                    |(_, detector)| detector,
                );
                if caught.is_none() {
                    for gesture in detector.pointer(event, true) {
                        emit(&hit, gesture, response);
                    }
                } else {
                    detector.cancel_all();
                }
                let mut velocity = Velocity::default();
                velocity.record(event.position, event.milliseconds);
                self.capture = Some(Capture {
                    pointer: event.id,
                    hit,
                    detector,
                    start: event.position,
                    last: event.position,
                    scroll_allowed,
                    scrolling: caught,
                    velocity,
                });
            }
            return;
        }
        let Some(mut capture) = self.capture.take() else {
            if let Some(hit) = hit {
                raw_pointer(&hit, event, response);
            }
            return;
        };
        raw_pointer(&capture.hit, event, response);
        if capture.scrolling.is_some() && event.id != capture.pointer {
            self.capture = Some(capture);
            return;
        }
        let profile = self.motion_profile();
        if event.phase == PointerPhase::Move && event.id == capture.pointer {
            let delta = event.position.delta(capture.last);
            let travel = event.position.delta(capture.start);
            capture.last = event.position;
            capture.velocity.record(event.position, event.milliseconds);
            let editable = matches!(capture.hit.kind, NodeKind::Input | NodeKind::TextArea);
            let touch_scroll = profile != ScrollPhysics::Direct
                && capture.hit.kind == NodeKind::TextArea
                && travel.y.abs() > travel.x.abs();
            let target = capture.scrolling.or_else(|| {
                if !capture.scroll_allowed
                    || (editable && !touch_scroll)
                    || (capture.hit.gestures.contains(Gesture::PAN)
                        && !capture.detector.pan_yields_to_scroll(travel))
                {
                    return None;
                }
                let axis = if travel.x.abs() > travel.y.abs() {
                    Axis::Horizontal
                } else {
                    Axis::Vertical
                };
                self.scroll_target_along(&capture.hit, Some(axis))
            });
            if let Some(key) = target
                && let Some((axis, bounds, sign)) = self.scroll_bounds(key)
            {
                let moved = capture.scrolling.is_some();
                let mut shift = -axis_value(axis, delta) * sign;
                let along = -axis_value(axis, travel) * sign;
                let crossed_slop = if profile == ScrollPhysics::Direct {
                    capture.start.distance(event.position) > profile.slop()
                } else {
                    along.abs() > profile.slop()
                };
                if moved || crossed_slop {
                    if !moved {
                        capture.scrolling = Some(key);
                        if let Some(edit) = self.edits.get_mut(&key) {
                            edit.follow_caret = false;
                        }
                        for gesture in capture.detector.cancel_all() {
                            emit(&capture.hit, gesture, response);
                        }
                        if profile != ScrollPhysics::Direct {
                            shift = along - profile.slop() * along.signum();
                        }
                    }
                    if profile == ScrollPhysics::Direct && axis == Axis::Horizontal && shift == 0.0
                    {
                        shift = -delta.y;
                    }
                    response.redraw |= self
                        .scroll
                        .entry(key)
                        .or_default()
                        .drag(shift, bounds, profile, self.now);
                }
            }
            if capture.scrolling.is_none()
                && editable
                && let Some(index) = capture.hit.text_position(event.position)
            {
                let edit = self.edits.get_mut(&capture.hit.key).unwrap();
                edit.step(index, true);
                selected(&capture.hit, edit, response);
                response.redraw = true;
            }
        }
        if let Some(key) = capture.scrolling {
            if event.phase == PointerPhase::Move {
                self.capture = Some(capture);
            } else if let Some((axis, bounds, sign)) = self.scroll_bounds(key) {
                let speed = if event.phase == PointerPhase::Up {
                    if event.position != capture.last {
                        capture.velocity.record(event.position, event.milliseconds);
                    }
                    capture.velocity.release(axis, event.milliseconds)
                } else {
                    0.0
                };
                let position = self.scroll.entry(key).or_default();
                position.fit(bounds);
                position.reveal(self.now);
                position.release(speed * sign, profile, self.now);
            }
        } else {
            let inside = self.capture_contains(&capture, event.position);
            for gesture in capture.detector.pointer(event, inside) {
                emit(&capture.hit, gesture, response);
                response.redraw = true;
            }
            if capture.detector.is_active() {
                self.capture = Some(capture);
            } else if capture.detector.waiting_for_tap() {
                self.pending_taps
                    .insert(capture.hit.key, (capture.hit, capture.detector));
            }
        }
    }

    fn scrollbar_pointer(&mut self, event: PointerEvent, response: &mut UiResponse) -> bool {
        if let Some(drag) = &self.scrollbar_drag {
            if drag.pointer != event.id {
                return true;
            }
            let key = drag.key;
            let mut still_hovered = false;
            if let Some(hit) = self
                .hits
                .iter()
                .find(|hit| hit.key == key && hit.scrollbar.is_some())
                && let Some(position) = self.scroll.get_mut(&key)
            {
                let (axis, bounds, sign) = hit.scroll_geometry();
                let bar = hit.scrollbar.unwrap();
                still_hovered = self.scroll_physics == ScrollPhysics::Direct
                    && bar.track.contains(event.position)
                    && hit.clip.contains(event.position);
                if event.phase == PointerPhase::Move && bar.travel > 0.0 {
                    let delta = axis_value(axis, event.position.delta(drag.start));
                    position.offset = (drag.offset + delta * bounds.max / bar.travel * sign)
                        .clamp(0.0, bounds.max);
                }
                position.reveal(self.now);
            }
            if matches!(event.phase, PointerPhase::Up | PointerPhase::Cancel) {
                self.scrollbar_drag = None;
                self.scrollbar_hover =
                    (event.phase == PointerPhase::Up && still_hovered).then_some(key);
            }
            response.redraw = true;
            return true;
        }
        if self.capture.is_some() {
            return false;
        }
        let at = event.position;
        let track = self.scrollbar_at(at);
        let hover = match event.phase {
            PointerPhase::Move => track.map(|(key, _)| key),
            PointerPhase::Up if self.scroll_physics == ScrollPhysics::Direct => {
                track.map(|(key, _)| key)
            }
            _ => None,
        };
        if event.phase == PointerPhase::Down
            && let Some((key, bar)) = track
            && bar.thumb.contains(at)
            && let Some(position) = self.scroll.get_mut(&key)
            && (bar.always
                || self.scrollbar_hover == Some(key)
                || position.indicator(self.now) > 0.0)
        {
            position.stop();
            position.reveal(self.now);
            if let Some(edit) = self.edits.get_mut(&key) {
                edit.follow_caret = false;
            }
            self.scrollbar_drag = Some(ScrollbarDrag {
                pointer: event.id,
                key,
                start: at,
                offset: position.offset,
            });
            self.scrollbar_hover = None;
            response.redraw = true;
            return true;
        }
        response.redraw |= self.set_scrollbar_hover(hover);
        false
    }

    fn scrollbar_at(&self, at: Point) -> Option<(u64, Scrollbar)> {
        self.hits[self.scroll_floor(at)..]
            .iter()
            .rev()
            .find_map(|hit| {
                let bar = hit.scrollbar?;
                (bar.travel > 0.0 && hit.clip.contains(at) && bar.track.contains(at))
                    .then_some((hit.key, bar))
            })
    }

    fn set_scrollbar_hover(&mut self, hover: Option<u64>) -> bool {
        if hover != self.scrollbar_hover {
            if let Some(position) = self
                .scrollbar_hover
                .and_then(|key| self.scroll.get_mut(&key))
            {
                position.reveal(self.now);
            }
            self.scrollbar_hover = hover;
            true
        } else {
            false
        }
    }

    fn hover(&mut self, event: PointerEvent, response: &mut UiResponse) {
        let next = (event.phase == PointerPhase::Move)
            .then(|| self.hover_target(event.position).cloned())
            .flatten();
        self.update_hover(next, event.position, true, response);
    }

    fn hover_target(&self, point: Point) -> Option<&Hit> {
        self.layers.hover_floor().and_then(|floor| {
            self.hits[floor.max(self.pointer_floor(point))..]
                .iter()
                .rev()
                .find(|hit| hit.gestures.contains(Gesture::HOVER) && hit.contains(point))
        })
    }

    fn update_hover(
        &mut self,
        next: Option<Hit>,
        point: Point,
        moved: bool,
        response: &mut UiResponse,
    ) {
        if self.hover_gesture.as_ref().map(|hit| hit.key) == next.as_ref().map(|hit| hit.key) {
            if moved && let Some(hit) = next {
                emit(
                    &hit,
                    GestureEvent::new(Gesture::HOVER, GesturePhase::Changed, point),
                    response,
                );
            }
        } else {
            if let Some(hit) = self.hover_gesture.take() {
                emit(
                    &hit,
                    GestureEvent::new(Gesture::HOVER, GesturePhase::Ended, point),
                    response,
                );
            }
            if let Some(hit) = &next {
                emit(
                    hit,
                    GestureEvent::new(Gesture::HOVER, GesturePhase::Began, point),
                    response,
                );
            }
            self.hover_gesture = next;
        }
    }

    pub(super) fn reconcile_hover_after_paint(&mut self) {
        if self.hover_tracking
            && let Some(point) = self.pointer
        {
            let next = self.hover_target(point);
            if self.hover_gesture.as_ref().map(|hit| hit.key) != next.map(|hit| hit.key) {
                let next = next.cloned();
                let mut response = UiResponse::default();
                self.update_hover(next, point, false, &mut response);
                self.hover_updates.append(&mut response.actions);
            }
            if self.capture.is_none() && self.scrollbar_drag.is_none() {
                let next = self
                    .menu
                    .is_none()
                    .then(|| self.scrollbar_at(point))
                    .flatten()
                    .map(|(key, _)| key);
                self.hover_redraw |= self.set_scrollbar_hover(next);
            }
        }
    }

    fn flush_hover_updates(&mut self, response: &mut UiResponse) {
        response.redraw |= core::mem::take(&mut self.hover_redraw);
        if !self.hover_updates.is_empty() {
            self.hover_updates.append(&mut response.actions);
            core::mem::swap(&mut self.hover_updates, &mut response.actions);
        }
    }

    fn end_hover(&mut self, position: Point, response: &mut UiResponse) {
        if let Some(hit) = self.hover_gesture.take() {
            emit(
                &hit,
                GestureEvent::new(Gesture::HOVER, GesturePhase::Ended, position),
                response,
            );
        }
        self.hover_tracking = false;
        response.redraw |= self.pointer.take().is_some();
    }

    #[cfg(any(feature = "desktop", test))]
    pub(crate) fn pointer_left(&mut self, position: Point) -> UiResponse {
        let mut response = UiResponse::default();
        self.menu_hold = None;
        self.scrollbar_hover = None;
        // A captured drag can continue past the view edge and release outside.
        self.end_hover(position, &mut response);
        self.flush_hover_updates(&mut response);
        response
    }

    fn trackpad(&self, event: GestureEvent, response: &mut UiResponse) {
        let floor = if matches!(event.gesture, Gesture::WHEEL | Gesture::WHEEL_ZOOM) {
            self.scroll_floor(event.position)
        } else {
            self.pointer_floor(event.position)
        };
        if let Some(hit) = self.hits[floor..]
            .iter()
            .rev()
            .find(|hit| hit.contains(event.position) && hit.gestures.contains(event.gesture))
        {
            emit(hit, event, response);
        }
    }

    pub(super) fn hit_at(&self, point: Point) -> Option<&Hit> {
        self.hits[self.pointer_floor(point)..]
            .iter()
            .rev()
            .find(|hit| !hit.passive_hover && hit.contains(point))
    }

    pub(super) fn focused_edit(&self) -> Option<Hit> {
        self.focused_edit_hit().cloned()
    }

    pub(super) fn focused_edit_hit(&self) -> Option<&Hit> {
        let key = self.focus?;
        self.hits[self.layers.focus_floor()..]
            .iter()
            .find(|hit| hit.key == key && matches!(hit.kind, NodeKind::Input | NodeKind::TextArea))
    }

    #[cfg(all(feature = "desktop", any(target_os = "ios", target_os = "android")))]
    pub(crate) fn mobile_input(&self) -> u32 {
        self.focused_edit()
            .filter(|hit| !hit.read_only)
            .map_or(0, |hit| match (hit.kind, hit.input_kind) {
                (NodeKind::TextArea, _) => 2,
                (_, crate::InputKind::Number) => 3,
                (_, crate::InputKind::Date) => 4,
                (_, crate::InputKind::Phone) => 5,
                (_, crate::InputKind::Digits) => 6,
                _ => 1,
            })
    }

    pub(super) fn scroll_target(&self, hit: &Hit) -> Option<u64> {
        self.scroll_target_along(hit, None)
    }

    fn scroll_target_along(&self, hit: &Hit, axis: Option<Axis>) -> Option<u64> {
        let mut candidate = Some(hit);
        let mut nearest = None;
        while let Some(hit) = candidate {
            if hit.max_scroll > 0.0 {
                nearest = nearest.or(Some(hit.key));
                if axis.is_none_or(|axis| hit.scroll_axis == axis) {
                    return Some(hit.key);
                }
            }
            candidate = hit.scroll.and_then(|parent| {
                self.hits
                    .iter()
                    .find(|hit| hit.key == parent && hit.scroll != Some(parent))
            });
        }
        nearest
    }

    pub(super) fn scroll_by(&mut self, key: u64, delta: Point) -> bool {
        let Some((axis, bounds, sign)) = self.scroll_bounds(key) else {
            return false;
        };
        let amount = match axis {
            Axis::Vertical => delta.y,
            Axis::Horizontal => {
                if delta.x != 0.0 {
                    delta.x * sign
                } else if self.hits.iter().any(|hit| hit.key == key && hit.axis_only) {
                    0.0
                } else {
                    delta.y
                }
            }
        };
        let moved = self
            .scroll
            .entry(key)
            .or_default()
            .shift(amount, bounds, self.now);
        if moved && let Some(edit) = self.edits.get_mut(&key) {
            edit.follow_caret = false;
        }
        moved
    }

    fn scroll_bounds(&self, key: u64) -> Option<(Axis, ScrollBounds, f32)> {
        self.hits
            .iter()
            .find(|hit| hit.key == key && hit.max_scroll > 0.0)
            .map(Hit::scroll_geometry)
    }

    fn tick_scrolling(&mut self, before: u64, now: u64) -> bool {
        let profile = self.motion_profile();
        let held = self
            .capture
            .as_ref()
            .and_then(|capture| capture.scrolling)
            .or_else(|| self.scrollbar_drag.as_ref().map(|drag| drag.key));
        let mut changed = false;
        for (&key, position) in &mut self.scroll {
            if position.animating() {
                if let Some(hit) = self
                    .hits
                    .iter()
                    .find(|hit| hit.key == key && hit.max_scroll > 0.0)
                {
                    let (_, bounds, _) = hit.scroll_geometry();
                    changed |= position.tick(profile, bounds, now);
                } else {
                    position.stop();
                }
            }
            if held != Some(key)
                && self.scrollbar_hover != Some(key)
                && position.indicator(before) != position.indicator(now)
            {
                changed |= self
                    .hits
                    .iter()
                    .any(|hit| hit.key == key && hit.scrollbar.is_some_and(|bar| !bar.always));
            }
        }
        changed
    }

    fn wheel(&mut self, position: Point, delta: Point) -> bool {
        let region = self.scroll_region_at(position);
        let above = region.map_or_else(|| self.layers.hit_floor(position), |region| region.end);
        let candidates: Vec<_> = self.hits[above..]
            .iter()
            .rev()
            .filter(|hit| hit.contains(position))
            .map(|hit| (hit.key, hit.max_scroll > 0.0))
            .collect();
        if candidates
            .into_iter()
            .any(|(key, container)| self.wheel_hit(key, container, delta))
        {
            return true;
        }
        let Some(region) = region else {
            return false;
        };

        let mut hits = &self.hits[region.start..region.end];
        let mut next = hits
            .iter()
            .rposition(|hit| !hit.passive_hover && hit.contains(position));
        let mut chain = Vec::new();
        while let Some(index) = next {
            let hit = &hits[index];
            chain.push((hit.key, (hit.max_scroll > 0.0).then_some(hit.scroll_axis)));
            hits = &hits[..index];
            next = hit.scroll.and_then(|parent| {
                hits.iter()
                    .rposition(|hit| hit.key == parent && hit.contains(position))
            });
        }

        let axis = if delta.x.abs() > delta.y.abs() {
            Axis::Horizontal
        } else {
            Axis::Vertical
        };
        let preferred = chain.iter().any(|(_, scroll)| *scroll == Some(axis));
        if chain
            .iter()
            .copied()
            .filter(|&(_, scroll)| scroll.is_none_or(|scroll| scroll == axis))
            .any(|(key, scroll)| self.wheel_hit(key, scroll.is_some(), delta))
        {
            return true;
        }

        // Keep vertical mouse-wheel input usable on a horizontal-only surface.
        // Otherwise the second axis requires an actual component of the gesture.
        let secondary = match axis {
            Axis::Horizontal => delta.y != 0.0,
            Axis::Vertical => delta.x != 0.0 || !preferred,
        };
        secondary
            && chain
                .into_iter()
                .filter(|&(_, scroll)| scroll.is_some_and(|scroll| scroll != axis))
                .any(|(key, _)| self.wheel_hit(key, true, delta))
    }

    fn wheel_hit(&mut self, key: u64, container: bool, delta: Point) -> bool {
        (container && self.scroll_by(key, delta))
            || self
                .edits
                .get_mut(&key)
                .is_some_and(|edit| edit.document().is_some() && edit.scroll(delta))
    }

    fn input_region_at(&self, position: Point, surfaces_only: bool) -> Option<InputRegion> {
        let floor = self.layers.hit_floor(position);
        self.input_regions.iter().rev().copied().find(|region| {
            region.start >= floor
                && (!surfaces_only || region.surface.is_some())
                && region.clip.visible()
                && region.area.contains(position)
                && region.clip.contains(position)
        })
    }

    fn scroll_region_at(&self, position: Point) -> Option<InputRegion> {
        self.input_region_at(position, false)
    }

    fn scroll_floor(&self, position: Point) -> usize {
        self.scroll_region_at(position)
            .map_or_else(|| self.layers.hit_floor(position), |region| region.start)
    }

    pub(super) fn pointer_region_at(&self, position: Point) -> Option<InputRegion> {
        self.input_region_at(position, true)
    }

    pub(super) fn pointer_floor(&self, position: Point) -> usize {
        self.pointer_region_at(position)
            .map_or_else(|| self.layers.hit_floor(position), |region| region.start)
    }

    pub(super) fn hover_order_at(&self, position: Point) -> usize {
        self.pointer_region_at(position)
            .map_or(0, |region| region.order)
    }

    fn capture_contains(&self, capture: &Capture, point: Point) -> bool {
        capture.hit.contains(point)
            && (!capture.detector.is_pressed()
                || self.pointer_target_visible(capture.hit.key, point))
    }

    fn pointer_target_visible(&self, key: u64, point: Point) -> bool {
        self.pointer_region_at(point).is_none_or(|region| {
            self.hits[region.start..]
                .iter()
                .any(|hit| hit.key == key && hit.contains(point))
        })
    }

    fn activate_pointer_surface(&self, event: PointerEvent, response: &mut UiResponse) {
        if let Some(region) = self.pointer_region_at(event.position)
            && let Some(surface) = region.surface.filter(|surface| surface.id != 0)
            && !self.hits[region.end..]
                .iter()
                .any(|hit| !hit.passive_hover && hit.contains(event.position))
        {
            let mut action = pointer_action(surface.key, surface.id, event);
            action.target_bounds = Some(region.area.intersection(region.clip));
            response.actions.push(action);
        }
    }
}

#[cfg(test)]
mod scroll_boundary_tests {
    use super::*;
    use crate::{Direction, Entering, ImageFit, Pose, PresencePreset, ScrollPhysics};

    struct TestCanvas;

    impl Canvas for TestCanvas {
        fn fill(&mut self, _: Rect, _: Color, _: f32) {}
        fn text(&mut self, _: Point, _: &str, _: &str, _: f32, _: bool, _: Color) {}
        fn measure_text(&mut self, text: &str, _: &str, _: f32, _: bool) -> f32 {
            text.len() as f32 * 6.0
        }
        fn image(&mut self, _: Rect, _: &str, _: ImageFit) {}
        fn push_clip(&mut self, _: Rect) {}
        fn pop_clip(&mut self) {}
        fn push_transform(&mut self, _: Affine) -> bool {
            true
        }
        fn pop_transform(&mut self) {}
    }

    fn vertical(key: u64, width: f32, height: f32, content: f32) -> Node {
        Node::scroll_view()
            .key(key)
            .width(width)
            .height(height)
            .child(Node::view().height(content))
    }

    fn paint(ui: &mut Ui, root: &Node) {
        ui.paint(root, Size::new(400.0, 240.0), &mut TestCanvas);
    }

    fn wheel(ui: &mut Ui, x: f32, y: f32, dx: f32, dy: f32) -> UiResponse {
        ui.event(Event::Wheel {
            position: Point::new(x, y),
            dx,
            dy,
        })
    }

    #[test]
    fn a_window_at_its_edge_never_scrolls_other_windows_or_the_desktop() {
        let root = Node::stack()
            .child(vertical(1, 400.0, 240.0, 900.0))
            .child(vertical(2, 305.0, 180.0, 440.0).scroll_boundary())
            .child(
                Node::column()
                    .width(180.0)
                    .height(130.0)
                    .translate(55.0, 20.0)
                    .scroll_boundary()
                    .child(vertical(3, 180.0, 125.0, 355.0)),
            );
        let mut ui = Ui::new();
        paint(&mut ui, &root);
        assert!(wheel(&mut ui, 80.0, 50.0, 0.0, 500.0).redraw);
        paint(&mut ui, &root);
        assert_eq!(ui.scroll[&3].offset, 230.0);
        assert!(!wheel(&mut ui, 80.0, 50.0, 0.0, 30.0).redraw);
        assert_eq!(ui.scroll[&2].offset, 0.0);
        assert_eq!(ui.scroll[&1].offset, 0.0);

        assert!(wheel(&mut ui, 280.0, 50.0, 0.0, 30.0).redraw);
        assert_eq!(ui.scroll[&2].offset, 30.0);
        assert!(wheel(&mut ui, 375.0, 50.0, 0.0, 40.0).redraw);
        assert_eq!(ui.scroll[&1].offset, 40.0);
    }

    #[test]
    fn a_nested_scroll_chains_inside_its_boundary_using_the_gesture_axis() {
        let root = Node::stack().child(vertical(1, 400.0, 240.0, 900.0)).child(
            Node::scroll_view()
                .key(2)
                .width(230.0)
                .height(180.0)
                .scroll_boundary()
                .child(vertical(3, 230.0, 90.0, 160.0))
                .child(
                    Node::scroll_view()
                        .key(4)
                        .direction(Direction::Row)
                        .width(230.0)
                        .height(88.0)
                        .child(Node::view().width(440.0)),
                )
                .child(Node::view().height(300.0)),
        );
        let mut ui = Ui::new();
        paint(&mut ui, &root);
        assert!(wheel(&mut ui, 55.0, 35.0, 0.0, 100.0).redraw);
        assert_eq!(ui.scroll[&3].offset, 70.0);
        assert_eq!(ui.scroll[&2].offset, 0.0);
        assert!(wheel(&mut ui, 55.0, 35.0, 0.0, 20.0).redraw);
        assert_eq!(ui.scroll[&2].offset, 20.0);

        paint(&mut ui, &root);
        assert!(wheel(&mut ui, 55.0, 115.0, 2.0, 30.0).redraw);
        assert_eq!(ui.scroll[&2].offset, 50.0);
        assert_eq!(ui.scroll[&4].offset, 0.0);
        paint(&mut ui, &root);
        assert!(wheel(&mut ui, 55.0, 105.0, 25.0, 1.0).redraw);
        assert_eq!(ui.scroll[&4].offset, 25.0);
        assert_eq!(ui.scroll[&2].offset, 50.0);
        assert_eq!(ui.scroll[&1].offset, 0.0);
    }

    #[test]
    fn a_short_panel_contains_wheel_observers_and_touch_without_stealing_its_clicks() {
        let root = Node::stack()
            .child(vertical(1, 400.0, 240.0, 900.0))
            .child(
                vertical(2, 300.0, 180.0, 440.0)
                    .scroll_boundary()
                    .on_gesture(Gesture::WHEEL, GesturePhase::Changed, 100)
                    .on_gesture(Gesture::WHEEL_ZOOM, GesturePhase::Changed, 101),
            )
            .child(
                Node::column()
                    .width(160.0)
                    .height(75.0)
                    .translate(44.0, 20.0)
                    .scroll_boundary()
                    .child(Node::pressable().key(4).action(104).height(26.0)),
            );
        let mut ui = Ui::new();
        ui.set_scroll_physics(ScrollPhysics::Ios);
        paint(&mut ui, &root);
        let response = wheel(&mut ui, 70.0, 75.0, 2.0, 30.0);
        assert!(!response.redraw && response.actions.is_empty());
        let mut zoom = GestureEvent::new(
            Gesture::WHEEL_ZOOM,
            GesturePhase::Changed,
            Point::new(70.0, 75.0),
        );
        zoom.delta = Point::new(0.0, 30.0);
        let response = ui.event(Event::TrackpadGesture(zoom));
        assert!(!response.redraw && response.actions.is_empty());

        let pointer =
            |phase, y, now| Event::Pointer(PointerEvent::new(1, phase, Point::new(70.0, y), now));
        ui.event(pointer(PointerPhase::Down, 75.0, 10));
        ui.event(pointer(PointerPhase::Move, 40.0, 40));
        ui.event(pointer(PointerPhase::Up, 38.0, 60));
        assert_eq!(ui.scroll[&2].offset, 0.0);
        assert_eq!(ui.scroll[&1].offset, 0.0);

        ui.event(pointer(PointerPhase::Down, 32.0, 80));
        let release = ui.event(pointer(PointerPhase::Up, 32.0, 96));
        assert!(release.actions.iter().any(|action| action.id == 104));
        let response = wheel(&mut ui, 280.0, 70.0, 0.0, 30.0);
        assert!(response.redraw);
        assert!(response.actions.iter().any(|action| action.id == 100));
    }

    #[test]
    fn scroll_boundaries_follow_the_painted_transform_and_clip() {
        let root = Node::stack().child(vertical(1, 400.0, 240.0, 900.0)).child(
            Node::stack().width(160.0).height(115.0).child(
                Node::view()
                    .width(125.0)
                    .height(90.0)
                    .scroll_boundary()
                    .entering(
                        Entering::preset(PresencePreset::Fade(None))
                            .from(Pose::IDENTITY.translate(100.0, 0.0))
                            .duration(140),
                    ),
            ),
        );
        let mut ui = Ui::new();
        paint(&mut ui, &root);
        assert!(wheel(&mut ui, 30.0, 50.0, 0.0, 25.0).redraw);
        assert!(!wheel(&mut ui, 130.0, 50.0, 0.0, 25.0).redraw);
        assert!(wheel(&mut ui, 175.0, 50.0, 0.0, 25.0).redraw);
        assert_eq!(ui.scroll[&1].offset, 50.0);
    }

    #[test]
    fn a_pointer_surface_activates_before_a_child_edit_or_click() {
        let root = |activation, inert| {
            Node::stack()
                .child(Node::pressable().key(11).action(111))
                .child(
                    Node::column()
                        .key(20)
                        .width(200.0)
                        .height(145.0)
                        .translate(60.0, 20.0)
                        .pointer_surface(activation)
                        .inert(inert)
                        .child(Node::input().key(21).action(112))
                        .child(Node::pressable().key(22).action(113).height(40.0)),
                )
        };
        let mut ui = Ui::new();
        let send = |ui: &mut Ui, phase, y, now| {
            ui.event(Event::Pointer(PointerEvent::new(
                1,
                phase,
                Point::new(95.0, y),
                now,
            )))
        };
        paint(&mut ui, &root(114, false));
        let blank = send(&mut ui, PointerPhase::Down, 145.0, 10);
        assert_eq!(blank.actions[0].id, 114);
        assert!(
            send(&mut ui, PointerPhase::Up, 145.0, 21)
                .actions
                .is_empty()
        );

        let down = send(&mut ui, PointerPhase::Down, 35.0, 32);
        assert_eq!(down.actions[0].id, 114);
        assert_eq!(down.actions[0].kind, ActionKind::Pointer);
        assert_eq!(down.actions[0].target, 20);
        assert_eq!(
            down.actions[0].target_bounds,
            Some(Rect::new(60.0, 20.0, 200.0, 145.0))
        );
        assert_eq!(ui.focused(), Some(21));
        paint(&mut ui, &root(0, false));
        send(&mut ui, PointerPhase::Up, 35.0, 45);
        let edited = ui.event(Event::Text("new text".into()));
        assert!(edited.actions.iter().any(|action| action.id == 112));

        paint(&mut ui, &root(114, false));
        let down = send(&mut ui, PointerPhase::Down, 72.0, 59);
        assert_eq!(down.actions[0].id, 114);
        paint(&mut ui, &root(0, false));
        let released = send(&mut ui, PointerPhase::Up, 72.0, 70);
        assert_eq!(released.actions.len(), 1);
        assert_eq!(released.actions[0].id, 113);

        paint(&mut ui, &root(114, true));
        assert!(
            send(&mut ui, PointerPhase::Down, 145.0, 80)
                .actions
                .is_empty()
        );
        let below = send(&mut ui, PointerPhase::Up, 145.0, 90);
        assert_eq!(below.actions[0].id, 111);
    }

    #[test]
    fn a_passive_hover_strip_leaves_without_claiming_a_pointer_capture() {
        let root = Node::stack()
            .child(
                Node::view()
                    .width(150.0)
                    .height(35.0)
                    .window_drag_region(true),
            )
            .child(
                Node::pressable()
                    .key(13)
                    .action(116)
                    .width(65.0)
                    .height(30.0)
                    .translate(150.0, 0.0),
            )
            .child(Node::view().key(14).height(45.0).on_hover(117, 118));
        let mut ui = Ui::new();
        paint(&mut ui, &root);
        assert!(ui.is_window_drag_region(Point::new(75.0, 15.0)));
        let at = Point::new(180.0, 15.0);
        assert!(!ui.is_window_drag_region(at));
        let send = |ui: &mut Ui, phase, now| {
            ui.event(Event::Pointer(PointerEvent::new(1, phase, at, now)))
        };
        let entered = send(&mut ui, PointerPhase::Move, 10);
        assert_eq!(entered.actions[0].id, 117);
        send(&mut ui, PointerPhase::Down, 20);
        let exited = ui.pointer_left(at);
        assert_eq!(exited.actions[0].id, 118);
        assert!(ui.pointer_left(at).actions.is_empty());
        let released = send(&mut ui, PointerPhase::Up, 25);
        assert_eq!(released.actions[0].id, 116);
    }

    #[test]
    fn a_tap_waiting_for_its_second_click_does_not_fire_through_a_new_surface() {
        let center = Point::new(20.0, 20.0);
        let scene = Node::stack().child(
            Node::pressable()
                .key(1)
                .action(5)
                .gestures(Gesture::TAP | Gesture::DOUBLE_TAP),
        );
        for covered in [false, true] {
            let mut ui = Ui::new();
            paint(&mut ui, &scene);
            for (phase, time) in [(PointerPhase::Down, 10), (PointerPhase::Up, 20)] {
                let response = ui.event(Event::Pointer(PointerEvent::new(1, phase, center, time)));
                assert!(response.actions.is_empty());
            }
            if covered {
                let scene = scene.clone().child(Node::view().pointer_surface(0));
                paint(&mut ui, &scene);
            }
            assert_eq!(
                ui.event(Event::Tick(500)).actions.len(),
                usize::from(!covered)
            );
        }
    }
}
