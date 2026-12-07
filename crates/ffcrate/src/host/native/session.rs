use super::*;

impl Session {
    pub(super) fn monitors_frames(&self) -> bool {
        #[cfg(debug_assertions)]
        return self.profile.is_some();
        #[cfg(not(debug_assertions))]
        false
    }

    pub(super) fn add(&mut self, spec: &WindowSpec) -> u64 {
        let id = self.next_window;
        self.next_window += 1;
        #[cfg(feature = "release-diagnostics")]
        if let Some(recorder) = &self.release_diagnostics {
            recorder.record(crate::release_diagnostics::Event::OpenWindow(id));
        }
        #[cfg(target_os = "windows")]
        if spec.fullscreen {
            self.model
                .set_window_placement(id, crate::WindowPlacement::Fullscreen);
        }
        let view = View {
            window: id,
            route: spec.route.clone(),
        };
        let render = || self.model.render(self.scene.as_ref(), &view);
        #[cfg(not(debug_assertions))]
        let root = render();
        #[cfg(debug_assertions)]
        let (root, inspection_pending) = match &mut self.profile {
            Some(profile) if view.route == profile::ROUTE => {
                profile.window = Some(id);
                (profile.inspector.native_panel(true), None)
            }
            Some(profile) => {
                let start = Instant::now();
                let root = profile.inspector.styled(id, &view.route, render());
                let timing = (profile.now(), start.elapsed().as_secs_f64() * 1000.0);
                profile.timing(crate::devtools::TracePhase::Scene, id, start);
                profile
                    .inspector
                    .observe_tree(id, &view.route, &root, profile.now());
                (root, Some(timing))
            }
            None => (render(), None),
        };
        let mut ui = Ui::new();
        #[cfg(target_os = "ios")]
        ui.set_scroll_physics(crate::ScrollPhysics::Ios);
        #[cfg(target_os = "android")]
        ui.set_scroll_physics(crate::ScrollPhysics::Android);
        ui.set_reduced_motion(native::reduced_motion());
        #[cfg(debug_assertions)]
        let mut performance = profile::Overlay::new();
        #[cfg(debug_assertions)]
        if let Some(profile) = &self.profile
            && view.route != profile::ROUTE
            && profile.inspector.performance_visible()
        {
            performance.update(
                Some(profile.inspector.performance_panel(Some(id))),
                profile.inspector.performance_expanded(),
            );
        }
        self.windows.insert(
            id,
            Window {
                view,
                root,
                ui,
                presented: false,
                commit_ready: false,
                focus_after_paint: None,
                focus_redraw: false,
                redraw_on_tick: false,
                layout_scale: 0.0,
                #[cfg(debug_assertions)]
                inspection_pending,
                #[cfg(debug_assertions)]
                performance,
                #[cfg(debug_assertions)]
                developer: developer::Layer::default(),
                #[cfg(debug_assertions)]
                diagnostics: diagnostics::Surface::default(),
            },
        );
        id
    }

    pub(super) fn response(&mut self, id: u64, response: UiResponse, effects: &mut Vec<Effect>) {
        self.process(id, response, Vec::new(), effects, false);
    }

    pub(super) fn process(
        &mut self,
        id: u64,
        response: UiResponse,
        commands: Vec<WindowCommand>,
        effects: &mut Vec<Effect>,
        defer_view: bool,
    ) {
        let mut queue = VecDeque::from([(id, response)]);
        let mut pending = Some(commands);
        let mut changed = false;
        while let Some((id, response)) = queue.pop_front() {
            let mut commands = pending.take().unwrap_or_default();
            for mut action in response.actions {
                #[cfg(debug_assertions)]
                if self.debug_action(id, &action, effects) {
                    continue;
                }
                if action.kind == ActionKind::Press
                    && let Some(dialog) = self
                        .windows
                        .get(&id)
                        .and_then(|window| window.ui.file_dialog(action.target, action.id))
                {
                    effects.push(Effect::ChooseFiles(id, action.id, dialog));
                    continue;
                }
                changed = true;
                let window = self.windows.get(&id);
                action.window = window.map_or(0, |window| window.view.window);
                action.route =
                    window.map_or_else(|| "background".into(), |window| window.view.route.clone());
                #[cfg(debug_assertions)]
                let started = self.profile.as_ref().map(|_| Instant::now());
                #[cfg(feature = "release-diagnostics")]
                if let Some(recorder) = &self.release_diagnostics {
                    use crate::release_diagnostics::Event;
                    match action.kind {
                        ActionKind::Press | ActionKind::Submit | ActionKind::MenuSelect => {
                            recorder.record(Event::Action(action.id));
                        }
                        ActionKind::TaskFailed | ActionKind::WorkletFailed => {
                            recorder.record(Event::TaskFailed(action.id));
                        }
                        _ => {}
                    }
                }
                self.scene.update(&mut self.model, &action, &mut commands);
                #[cfg(debug_assertions)]
                if let (Some(started), Some(profile)) = (started, &mut self.profile) {
                    profile.timing(crate::devtools::TracePhase::Update, id, started);
                }
            }
            if let Some(window) = self.windows.get(&id)
                && response.request_paste
            {
                effects.push(Effect::Paste(id, window.ui.focused_rich()));
            }
            if response.redraw {
                if defer_view && let Some(window) = self.windows.get_mut(&id) {
                    window.redraw_on_tick = true;
                } else {
                    effects.push(Effect::Invalidate(id));
                }
            }
            if let Some(control) = response.window_control {
                effects.push(match control {
                    WindowControl::Close => Effect::Close(id),
                    WindowControl::Minimize => Effect::Minimize(id),
                    WindowControl::ToggleMaximized => Effect::ToggleMaximized(id),
                });
            }
            if let Some(text) = response.clipboard {
                effects.push(Effect::Clipboard(text, response.rich_clipboard));
            }
            if let Some(url) = response.open_browser {
                commands.push(WindowCommand::OpenBrowser(url));
            }
            for command in commands {
                match command {
                    #[cfg(debug_assertions)]
                    WindowCommand::DebugDiagnostic(report) => {
                        if let Some(profile) = &mut self.profile {
                            profile
                                .inspector
                                .report_diagnostic(id, profile.now(), report);
                        }
                    }
                    WindowCommand::Open(spec) => effects.push(Effect::Open(self.add(&spec), spec)),
                    WindowCommand::Show(spec) => effects.push(self.show(spec)),
                    WindowCommand::Close(id) => effects.push(Effect::Close(id)),
                    WindowCommand::ToggleFullscreen(id) => {
                        effects.push(Effect::ToggleFullscreen(id))
                    }
                    WindowCommand::ToggleMaximized(id) => effects.push(Effect::ToggleMaximized(id)),
                    WindowCommand::Minimize(id) => effects.push(Effect::Minimize(id)),
                    WindowCommand::ToggleMenuBarExtra => effects.extend(self.toggle_extra()),
                    WindowCommand::Quit => effects.push(Effect::Quit),
                    WindowCommand::RunTask(_) | WindowCommand::RunTaskWith { .. } => {
                        let (task, input) = match command {
                            WindowCommand::RunTask(task) => (task, Vec::new()),
                            WindowCommand::RunTaskWith { task, input } => (task, input),
                            _ => unreachable!(),
                        };
                        if let Err(error) = self.jobs.start(task, id, input) {
                            let mut action = Action::new(0, task, ActionKind::TaskFailed);
                            action.value = error;
                            #[cfg(debug_assertions)]
                            self.report_async_failure(id, &action);
                            queue.push_back((
                                id,
                                UiResponse {
                                    actions: vec![action],
                                    ..Default::default()
                                },
                            ));
                        }
                    }
                    WindowCommand::ChooseFiles { action, dialog } => {
                        effects.push(Effect::ChooseFiles(id, action, dialog))
                    }
                    WindowCommand::ChooseDirectory {
                        action,
                        title,
                        initial_directory,
                    } => effects.push(Effect::ChooseDirectory {
                        window: id,
                        action,
                        title,
                        initial_directory,
                    }),
                    WindowCommand::ReleaseFile(_) => {}
                    WindowCommand::ChoosePhotos { action, mut picker } => {
                        picker.limit = picker.limit.clamp(1, 100);
                        effects.push(Effect::ChoosePhotos(id, action, picker))
                    }
                    WindowCommand::ExportDocuments { action, paths } => {
                        effects.push(Effect::ExportDocuments(id, action, paths))
                    }
                    WindowCommand::Notification(request) => {
                        effects.push(Effect::Notification(id, request))
                    }
                    WindowCommand::System(request) => effects.push(Effect::System(id, request)),
                    WindowCommand::CopyText(value) => effects.push(Effect::Clipboard(value, None)),
                    WindowCommand::OpenBrowser(url)
                        if crate::navigation::deeplink::browser_url(&url) =>
                    {
                        effects.push(Effect::OpenBrowser(url))
                    }
                    WindowCommand::OpenBrowser(_) => {
                        eprintln!("FFCrate: rejected a non-browser URL")
                    }
                    WindowCommand::Worklet(command) => {
                        if let Some(action) = self.worklets.command(id, command) {
                            #[cfg(debug_assertions)]
                            self.report_async_failure(id, &action);
                            queue.push_back((
                                id,
                                UiResponse {
                                    actions: vec![action],
                                    ..Default::default()
                                },
                            ));
                        }
                    }
                    WindowCommand::Edit {
                        window,
                        target,
                        command,
                    } => {
                        if let Some(view) = self.windows.get_mut(&window) {
                            queue.push_back((window, view.ui.edit_rich(target, command)));
                        }
                    }
                    WindowCommand::FocusWidget {
                        window,
                        target,
                        select_all,
                    } => {
                        if let Some(view) = self.windows.get_mut(&window) {
                            if !view.ui.focus_widget(target, select_all) {
                                view.focus_after_paint = Some((target, select_all));
                            }
                            effects.push(Effect::Invalidate(window));
                        }
                    }
                }
            }
        }
        if changed {
            if defer_view {
                self.pending_refresh = true;
            } else {
                self.refresh(effects);
            }
        }
    }

    pub(super) fn refresh(&mut self, effects: &mut Vec<Effect>) {
        self.pending_refresh = false;
        self.refresh_matching(effects, |_| true);
    }

    pub(super) fn refresh_matching(
        &mut self,
        effects: &mut Vec<Effect>,
        matches: impl Fn(u64) -> bool,
    ) {
        for (&id, window) in &mut self.windows {
            if !matches(id) {
                continue;
            }
            #[cfg(debug_assertions)]
            if window.view.route == profile::ROUTE {
                continue;
            }
            #[cfg(debug_assertions)]
            let start = Instant::now();
            let root = self.model.render(self.scene.as_ref(), &window.view);
            #[cfg(debug_assertions)]
            let root = if let Some(profile) = &mut self.profile {
                let root = profile.inspector.styled(id, &window.view.route, root);
                window.inspection_pending =
                    Some((profile.now(), start.elapsed().as_secs_f64() * 1000.0));
                profile.timing(crate::devtools::TracePhase::Scene, id, start);
                profile
                    .inspector
                    .observe_tree(id, &window.view.route, &root, profile.now());
                root
            } else {
                root
            };
            let changed = root != window.root;
            // An equivalent rendered tree can contain newer hook diagnostics.
            if changed || cfg!(debug_assertions) {
                window.root = root;
            }
            if changed {
                window.ui.invalidate_layout();
                window.presented = false;
                effects.push(Effect::Invalidate(id));
            }
            window.commit_ready = window.presented;
        }
    }

    #[cfg(debug_assertions)]
    pub(super) fn debug_action(
        &mut self,
        id: u64,
        action: &Action,
        effects: &mut Vec<Effect>,
    ) -> bool {
        use crate::devtools::{
            CLOSE_INSPECTOR, COPY_ELEMENT_REFERENCE, PICK_ELEMENT, PICK_FROM_INSPECTOR, TOGGLE,
            TOGGLE_INSPECTOR_WINDOW,
        };

        let Some(profile) = &mut self.profile else {
            return false;
        };
        let detached = profile.window == Some(id);
        let inline = profile.inline == Some(id);
        if action.kind == ActionKind::Press {
            if profile.inspector.diagnostics_mut().action(action.id) {
                profile.diagnostic_window = Some(id);
                if action.id == crate::devtools::diagnostics::OPEN {
                    profile.inspector.dismiss_dev_menu(id);
                    self.refresh_developer(effects);
                }
                self.refresh_diagnostics(effects);
                return true;
            }
            if action.id == TOGGLE {
                let target = if detached {
                    profile.inspector.window()
                } else {
                    Some(id)
                };
                if let Some(target) = target {
                    if profile.window.is_none() && profile.inline.is_none() {
                        profile.inspector.select_window(target);
                    }
                    let open_detached = profile.window.is_some()
                        || profile.inline.is_none()
                            && !cfg!(any(target_os = "ios", target_os = "android"));
                    self.show_inspector(target, open_detached, effects);
                }
                return true;
            }
            if action.id == TOGGLE_INSPECTOR_WINDOW && (detached || inline) {
                if let Some(target) = profile.inspector.window() {
                    self.show_inspector(target, inline, effects);
                }
                return true;
            }
            if action.id == CLOSE_INSPECTOR && (detached || inline) {
                if detached {
                    effects.push(Effect::Close(id));
                } else {
                    profile.inline = None;
                    self.refresh_inspector(effects);
                }
                return true;
            }
            if action.id == COPY_ELEMENT_REFERENCE {
                if let Some(reference) = profile.inspector.element_reference() {
                    effects.push(Effect::Clipboard(reference, None));
                }
                return true;
            }
            let picking = matches!(action.id, PICK_ELEMENT | PICK_FROM_INSPECTOR);
            let target = if picking && (detached || action.id == PICK_FROM_INSPECTOR) {
                let Some(window) = profile.inspector.window() else {
                    return true;
                };
                window
            } else {
                id
            };
            let selecting = profile.inspector.developer_mode(target)
                == crate::devtools::DeveloperMode::Selecting;
            if profile.inspector.developer_action(target, action.id) {
                if picking {
                    self.capture_inspector();
                    if target != id {
                        effects.push(Effect::Focus(target));
                    }
                    effects.push(Effect::Invalidate(target));
                } else if selecting && action.id == crate::devtools::CLOSE_DEV_MENU {
                    self.focus_inspector(target, effects);
                }
                self.refresh_inspector(effects);
                self.refresh_performance(effects);
                return true;
            }
            if action.id == crate::devtools::COPY_PERFORMANCE_TRACE {
                if let Some(report) = profile.inspector.performance_report() {
                    effects.push(Effect::CopyTrace {
                        text: report,
                        saved_path: None,
                    });
                }
                return true;
            }
            #[cfg(feature = "agent")]
            if action.id == crate::devtools::COPY_ELEMENT_CONTEXT {
                if let Some(context) = profile.inspector.agent_selected_context() {
                    effects.push(Effect::Clipboard(context, None));
                }
                return true;
            }
            if action.id == crate::devtools::SAVE_PERFORMANCE_TRACE {
                if let Some(report) = profile.inspector.performance_report() {
                    match profile::save_trace(&report) {
                        Ok(path) => {
                            effects.push(Effect::CopyTrace {
                                text: path.to_string_lossy().into_owned(),
                                saved_path: Some(path),
                            });
                        }
                        Err(error) => {
                            profile
                                .inspector
                                .trace_notice(format!("Could not save the trace. {error}"));
                            self.refresh_inspector(effects);
                            self.refresh_performance(effects);
                        }
                    }
                }
                return true;
            }
            if profile
                .inspector
                .performance_action(action.id, profile.now())
            {
                self.refresh_inspector(effects);
                self.refresh_performance(effects);
                return true;
            }
        }
        if detached || inline && crate::devtools::Inspector::is_panel_action(action.id) {
            let before = profile
                .inspector
                .highlight()
                .map(|target| (target.window, target.native_key));
            let changed = profile
                .inspector
                .action(action.id, action.kind, &action.value, &mut self.model)
                .is_some();
            let after = profile
                .inspector
                .highlight()
                .map(|target| (target.window, target.native_key));
            if before != after {
                effects.extend(
                    before
                        .into_iter()
                        .chain(after)
                        .map(|(window, _)| Effect::Invalidate(window)),
                );
            }
            if changed {
                self.refresh(effects);
                self.capture_inspector();
            }
            self.refresh_inspector(effects);
            return true;
        }
        false
    }

    #[cfg(debug_assertions)]
    fn show_inspector(&mut self, target: u64, detached: bool, effects: &mut Vec<Effect>) {
        let Some(profile) = &mut self.profile else {
            return;
        };
        profile.inspector.dismiss_dev_menu(target);
        if let Some(window) = profile.inspector.picking_window() {
            profile.inspector.dismiss_dev_menu(window);
        }
        let existing = profile.window;
        profile.inline = if detached { None } else { Some(target) };
        self.capture_inspector();
        if detached {
            if let Some(window) = existing {
                effects.push(Effect::Focus(window));
            } else {
                let spec = WindowSpec::new("FFCrate DevTools", profile::ROUTE, 730, 650);
                effects.push(Effect::Open(self.add(&spec), spec));
            }
        } else {
            effects.extend(existing.map(Effect::Close));
            effects.push(Effect::Focus(target));
        }
        self.refresh_inspector(effects);
        self.reveal_inspector_selection();
    }

    #[cfg(debug_assertions)]
    fn focus_inspector(&self, target: u64, effects: &mut Vec<Effect>) {
        if let Some(window) = self.profile.as_ref().and_then(|profile| profile.window)
            && window != target
        {
            effects.push(Effect::Focus(window));
        }
    }

    #[cfg(debug_assertions)]
    fn reveal_inspector_selection(&mut self) {
        let Some(profile) = &self.profile else { return };
        if let Some(id) = profile.inline
            && let Some(view) = self.windows.get_mut(&id)
        {
            view.developer.reveal_selected(&profile.inspector);
        } else if let Some(id) = profile.window
            && let Some(view) = self.windows.get_mut(&id)
        {
            profile.inspector.reveal_selected(&mut view.ui);
        }
    }

    #[cfg(debug_assertions)]
    pub(super) fn capture_inspector(&mut self) {
        let Some(profile) = &mut self.profile else {
            return;
        };
        let started = Instant::now();
        let mut captured = false;
        for (&id, window) in &mut self.windows {
            if let Some((at, cost)) = window.inspection_pending.take() {
                profile.inspector.capture(
                    id,
                    &window.view.route,
                    &window.root,
                    &self.model,
                    at,
                    cost,
                );
                captured = true;
            }
        }
        if captured {
            profile.timing(crate::devtools::TracePhase::Inspector, 0, started);
        }
    }

    #[cfg(debug_assertions)]
    pub(super) fn refresh_inspector(&mut self, effects: &mut Vec<Effect>) {
        if let Some(profile) = &self.profile
            && let Some(id) = profile.window
            && let Some(window) = self.windows.get_mut(&id)
        {
            let root = profile.inspector.native_panel(true);
            if root != window.root {
                window.root = root;
                window.ui.invalidate_layout();
                effects.push(Effect::Invalidate(id));
            }
        }
        self.refresh_developer(effects);
    }

    #[cfg(debug_assertions)]
    pub(super) fn report_async_failure(&mut self, window: u64, action: &Action) {
        use crate::devtools::diagnostics::{Kind, Report};

        let (kind, lane) = match action.kind {
            ActionKind::TaskFailed => (
                Kind::TaskFailure,
                if window == 0 { "Worker" } else { "Task" },
            ),
            ActionKind::WorkletFailed => (Kind::WorkletFailure, "Worklet"),
            _ => return,
        };
        if let Some(profile) = &mut self.profile {
            profile.inspector.report_issue(
                window,
                profile.now(),
                kind,
                &format!("{lane} #{}", action.id),
                Report {
                    error: true,
                    message: action.value.clone(),
                    source: None,
                },
            );
        }
    }

    #[cfg(debug_assertions)]
    pub(super) fn report_scene_refresh(&mut self) {
        use crate::devtools::diagnostics::{Kind, RefreshStatus};

        let Some(status) = self.scene.take_refresh_status() else {
            return;
        };
        let window = self.home_window().unwrap_or(0);
        let Some(profile) = &mut self.profile else {
            return;
        };
        let (kind, report) = match status {
            RefreshStatus::BuildFailed(report) => (Kind::BuildFailure, report),
            RefreshStatus::ModuleRejected(report) => (Kind::ReloadFailure, report),
            RefreshStatus::Applied => {
                profile.inspector.diagnostics_mut().resolve_refresh();
                return;
            }
        };
        profile
            .inspector
            .report_issue(window, profile.now(), kind, "Fast Refresh", report);
    }

    #[cfg(debug_assertions)]
    pub(super) fn refresh_diagnostics(&mut self, effects: &mut Vec<Effect>) {
        let Some(profile) = &self.profile else { return };
        let target = profile
            .diagnostic_window
            .filter(|id| self.windows.contains_key(id) && profile.window != Some(*id))
            .or_else(|| self.home_window())
            .or_else(|| {
                self.windows
                    .keys()
                    .copied()
                    .find(|id| profile.window != Some(*id))
            });
        for (&id, window) in &mut self.windows {
            if window
                .diagnostics
                .update((target == Some(id)).then(|| profile.inspector.diagnostics()))
            {
                effects.push(Effect::Invalidate(id));
            }
        }
    }

    #[cfg(debug_assertions)]
    pub(super) fn refresh_developer(&mut self, effects: &mut Vec<Effect>) {
        let Some(profile) = &self.profile else { return };
        let inspector = &profile.inspector;
        let refresh = self.scene.refresh_info();
        for (&id, window) in &mut self.windows {
            let frame = inspector
                .picked_element(id)
                .and_then(|target| window.ui.inspected_frame(target.native_key));
            let mode = inspector.developer_mode(id);
            let inline = profile.inline == Some(id)
                && inspector.picking_window().is_none()
                && mode == crate::devtools::DeveloperMode::Closed;
            let root = if inline {
                Some(inspector.native_panel(false))
            } else {
                inspector.developer_panel_with_refresh(id, frame, refresh)
            };
            if window
                .developer
                .update(root, mode, inspector.developer_at_top(), inline)
            {
                effects.push(Effect::Invalidate(id));
            }
        }
    }

    #[cfg(debug_assertions)]
    pub(super) fn developer_input(
        &mut self,
        window: u64,
        event: developer::Input,
        effects: &mut Vec<Effect>,
    ) {
        match event {
            developer::Input::Handled(response) => self.response(window, response, effects),
            developer::Input::Dismiss => {
                let Some(profile) = &mut self.profile else {
                    return;
                };
                let mode = profile.inspector.developer_mode(window);
                if profile.inline == Some(window) && mode == crate::devtools::DeveloperMode::Closed
                {
                    profile.inline = None;
                }
                profile.inspector.dismiss_dev_menu(window);
                profile.inspector.hover(None);
                if mode == crate::devtools::DeveloperMode::Selecting {
                    self.focus_inspector(window, effects);
                }
                self.refresh_inspector(effects);
            }
            developer::Input::Preview(position) => {
                if let Some(profile) = &mut self.profile
                    && let Some(view) = self.windows.get(&window)
                    && profile.inspector.preview_native(
                        window,
                        position
                            .into_iter()
                            .flat_map(|point| view.ui.inspected_keys_at(point)),
                    )
                {
                    effects.push(Effect::Invalidate(window));
                }
            }
            developer::Input::Pick(position) => {
                self.capture_inspector();
                if let Some(profile) = &mut self.profile
                    && let Some(target) = self.windows.get(&window)
                    && profile
                        .inspector
                        .pick_native(window, target.ui.inspected_keys_at(position))
                {
                    let complete = !profile.inspector.picking_element();
                    effects.push(Effect::Invalidate(window));
                    self.refresh_inspector(effects);
                    if complete {
                        self.reveal_inspector_selection();
                        effects.extend(
                            self.profile
                                .as_ref()
                                .and_then(|profile| profile.inline)
                                .map(Effect::Invalidate),
                        );
                        self.focus_inspector(window, effects);
                    }
                }
            }
        }
    }

    #[cfg(debug_assertions)]
    pub(super) fn refresh_performance(&mut self, effects: &mut Vec<Effect>) {
        let Some(profile) = &self.profile else { return };
        let visible = profile.inspector.performance_visible();
        let expanded = profile.inspector.performance_expanded();
        for (&id, window) in &mut self.windows {
            if window.view.route != profile::ROUTE
                && window.performance.update(
                    visible.then(|| profile.inspector.performance_panel(Some(id))),
                    expanded,
                )
            {
                effects.push(Effect::Invalidate(id));
            }
        }
    }

    pub(super) fn toggle_extra(&mut self) -> Option<Effect> {
        if let Some(id) = self.extra_window {
            return Some(Effect::Close(id));
        }
        let spec = self.extra.as_ref()?.content.clone();
        let id = self.add(&spec);
        self.extra_window = Some(id);
        Some(Effect::ShowExtra(id, spec))
    }

    pub(super) fn show(&mut self, spec: WindowSpec) -> Effect {
        if let Some((&id, _)) = self
            .windows
            .iter()
            .find(|(id, window)| Some(**id) != self.extra_window && window.view.route == spec.route)
        {
            Effect::Focus(id)
        } else {
            Effect::Open(self.add(&spec), spec)
        }
    }

    pub(super) fn home_window(&self) -> Option<u64> {
        let home = self.home.as_ref()?;
        self.windows
            .iter()
            .find(|(_, window)| window.view.route == home.route)
            .map(|(&id, _)| id)
    }

    pub(super) fn activate_home(&mut self, effects: &mut Vec<Effect>) -> u64 {
        if let Some(id) = self.home_window() {
            effects.push(Effect::Focus(id));
            id
        } else if let Some(spec) = self.home.clone() {
            let id = self.add(&spec);
            effects.push(Effect::Open(id, spec));
            id
        } else {
            0
        }
    }
}
