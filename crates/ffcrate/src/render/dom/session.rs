use super::*;

/// The browser session for any Scene. The application supplies routes, browser
/// events and a transport, then applies the JSON frame and calls `commit`.
pub struct Session<S> {
    scene: S,
    model: Model,
    view: View,
    previous: Option<Dom>,
    inputs: Inputs,
    file_picker: Option<FilePicker>,
    notifications: crate::notifications::ActivationGate,
    scroll: BTreeMap<u64, (f32, f32)>,
    feeds: BTreeMap<u64, (crate::widgets::feed::Rows, crate::Edges)>,
    indexed_feeds: BTreeMap<u64, (u64, f32)>,
    feed_events: BTreeMap<u64, (u64, crate::FeedViewport)>,
    pending_feeds: Vec<Action>,
    #[cfg(debug_assertions)]
    inspector: crate::devtools::Inspector,
    #[cfg(debug_assertions)]
    commit_root: Option<Node>,
    #[cfg(debug_assertions)]
    inspection_pending: Option<(Node, f64, f64)>,
}

impl<S: Scene> Session<S> {
    pub fn new(scene: S, model: Model, view: View) -> Self {
        Self {
            scene,
            model,
            view,
            previous: None,
            inputs: Inputs::default(),
            file_picker: None,
            notifications: crate::notifications::ActivationGate::default(),
            scroll: BTreeMap::new(),
            feeds: BTreeMap::new(),
            indexed_feeds: BTreeMap::new(),
            feed_events: BTreeMap::new(),
            pending_feeds: Vec::new(),
            #[cfg(debug_assertions)]
            inspector: crate::devtools::Inspector::default(),
            #[cfg(debug_assertions)]
            commit_root: None,
            #[cfg(debug_assertions)]
            inspection_pending: None,
        }
    }

    pub fn view(&self) -> &View {
        &self.view
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    pub fn model_mut(&mut self) -> &mut Model {
        &mut self.model
    }

    pub fn navigate(&mut self, route: impl Into<String>) {
        self.view.route = route.into();
    }

    pub fn render(&mut self) -> String {
        self.render_frame(false)
    }

    /// Resolve external store server snapshots during the first DOM adoption.
    pub fn hydrate(&mut self) -> String {
        self.render_frame(self.previous.is_none())
    }

    fn render_frame(&mut self, server_snapshot: bool) -> String {
        self.model.1.begin(self.view.window, server_snapshot);
        let root = self.scene.view(&self.model, &self.view);
        #[cfg(debug_assertions)]
        let root = self
            .inspector
            .styled(self.view.window, &self.view.route, root);
        self.inputs.refresh(&root);
        self.anchor_feeds(&root);
        let dom = Dom::project(&root, &self.scroll);
        let frame = self
            .previous
            .as_ref()
            .map_or_else(|| dom.snapshot(), |old| dom.patches(old));
        self.previous = Some(dom);
        #[cfg(debug_assertions)]
        {
            self.commit_root = Some(root);
        }
        frame
    }

    pub fn event(
        &mut self,
        kind: ActionKind,
        target: u64,
        action: u64,
        value: String,
    ) -> Vec<WindowCommand> {
        dispatch(
            &self.scene,
            &mut self.model,
            &self.view,
            target,
            action,
            kind,
            value,
        )
    }

    pub fn commit(&self) -> Vec<WindowCommand> {
        let mut commands = Vec::new();
        self.scene.commit(&self.model, &self.view, &mut commands);
        commands
    }

    /// Validate a notification reply and filter duplicate OS activations.
    pub fn notification(
        &mut self,
        action: u64,
        packet: &str,
        now: core::time::Duration,
    ) -> Option<Vec<WindowCommand>> {
        use crate::notifications::NotificationEvent;
        match NotificationEvent::decode(packet)? {
            NotificationEvent::Activated(activation) if action == 0 => {
                if !self.notifications.accept(now, &activation) {
                    return None;
                }
            }
            NotificationEvent::Dismissed(_) if action == 0 => {}
            NotificationEvent::Activated(_) | NotificationEvent::Dismissed(_) => return None,
            _ if action == 0 => return None,
            _ => {}
        }
        Some(self.event(ActionKind::Notification, 0, action, packet.into()))
    }

    pub fn take_invalidation(&self) -> bool {
        self.scene.take_invalidation(&self.model, self.view.window)
    }

    pub fn pointer(
        &mut self,
        target: u64,
        event: crate::PointerEvent,
        inside: bool,
    ) -> Option<Vec<WindowCommand>> {
        let actions = self.inputs.pointer(target, event, inside);
        self.input_actions(actions)
    }

    pub fn hover(&mut self, target: u64, event: crate::GestureEvent) -> Option<Vec<WindowCommand>> {
        let action = self.inputs.hover(target, event)?;
        self.input_actions(alloc::vec![action])
    }

    pub fn tick(&mut self, milliseconds: u64) -> Option<Vec<WindowCommand>> {
        let mut actions = self.inputs.tick(milliseconds);
        actions.append(&mut self.pending_feeds);
        let invalidated = self.take_invalidation();
        self.input_actions(actions)
            .or_else(|| invalidated.then(Vec::new))
    }

    pub fn item(&mut self, target: u64, id: u64, item: u64) -> Vec<WindowCommand> {
        let mut action = Action::new(target, id, ActionKind::ItemPress);
        action.item = Some(item);
        self.input_actions(alloc::vec![action]).unwrap_or_default()
    }

    /// Commit a drop between currently mounted items of this sortable collection.
    pub fn reorder(&mut self, group: u64, source: u64, target: u64) -> Option<Vec<WindowCommand>> {
        let action = self.inputs.reorder(group, source, target)?;
        self.input_actions(alloc::vec![action])
    }

    /// Commit a transfer between currently mounted columns of the same board.
    pub fn transfer(&mut self, change: crate::dnd::Transfer) -> Option<Vec<WindowCommand>> {
        let action = self.inputs.transfer(change)?;
        self.input_actions(alloc::vec![action])
    }

    /// Receive the files attached to the currently mounted drop zone.
    /// The host supplies repeating NUL-delimited name, object URL, MIME and byte size fields.
    pub fn files(&mut self, target: u64, id: u64, payload: &str) -> Option<Vec<WindowCommand>> {
        let (action_id, dialog) = self.inputs.file_drops.get(&target)?;
        if *action_id != id {
            return None;
        }
        let (action, mut commands) = Self::file_selection(target, id, dialog, None, payload);
        commands.extend(self.input_actions(alloc::vec![action]).unwrap_or_default());
        Some(commands)
    }

    /// Register a chooser before invoking the host file dialog from a user gesture.
    /// Pass the photo picker's limit to reject selections above it.
    pub fn begin_file_picker(
        &mut self,
        action: u64,
        dialog: FileDialog,
        limit: Option<u32>,
    ) -> bool {
        if self.file_picker.is_some() || dialog.save_name.is_some() {
            return false;
        }
        self.file_picker = Some(FilePicker {
            action,
            dialog,
            limit,
        });
        true
    }

    /// Complete the active request with the same payload as `files`, or a host error.
    pub fn file_picker_result(
        &mut self,
        id: u64,
        result: Result<&str, &str>,
    ) -> Option<Vec<WindowCommand>> {
        if self.file_picker.as_ref()?.action != id {
            return None;
        }
        let request = self.file_picker.take()?;
        let (action, mut commands) = match result {
            Ok(payload) => Self::file_selection(0, id, &request.dialog, request.limit, payload),
            Err(message) => {
                let mut action = Action::new(0, id, ActionKind::TaskFailed);
                action.value = message.into();
                (action, Vec::new())
            }
        };
        commands.extend(self.input_actions(alloc::vec![action]).unwrap_or_default());
        Some(commands)
    }

    fn file_selection(
        target: u64,
        id: u64,
        dialog: &FileDialog,
        limit: Option<u32>,
        payload: &str,
    ) -> (Action, Vec<WindowCommand>) {
        use crate::widgets::file_drop::{accepts, browser_files};
        let mut action = Action::new(target, id, ActionKind::FilesSelected);
        let files = browser_files(payload);
        if let Some(limit) = limit
            && files.iter().filter(|file| accepts(dialog, file)).count() > limit as usize
        {
            action.kind = ActionKind::TaskFailed;
            action.value = format!("Select at most {limit} files");
            return (
                action,
                files
                    .iter()
                    .filter_map(crate::SelectedFile::release)
                    .collect(),
            );
        }
        let mut release = Vec::new();
        for file in files {
            if accepts(dialog, &file) && (dialog.multiple || action.files.is_empty()) {
                if !action.value.is_empty() {
                    action.value.push('\0');
                }
                write!(
                    action.value,
                    "{}\0{}\0{}\0{}",
                    file.name,
                    file.source,
                    file.media_type.as_deref().unwrap_or(""),
                    file.size
                        .map(|size| size.to_string())
                        .as_deref()
                        .unwrap_or("")
                )
                .unwrap();
                action.files.push(file.source);
            } else if let Some(command) = file.release() {
                release.push(command);
            }
        }
        if action.files.is_empty() {
            if payload.is_empty() {
                action.kind = ActionKind::FilesCancelled;
            } else {
                action.kind = ActionKind::TaskFailed;
                action.value = "No files match the supported extensions.".into();
            }
        }
        (action, release)
    }

    fn anchor_feeds(&mut self, root: &Node) {
        fn collect(
            node: &Node,
            feeds: &mut BTreeMap<u64, (crate::widgets::feed::Rows, crate::Edges)>,
            indexed: &mut BTreeMap<u64, (u64, f32)>,
        ) {
            if let Some(rows) = &node.anchored_rows {
                feeds.insert(node.key, (rows.clone(), node.content_padding));
            }
            if let Some(rows) = node.indexed_rows {
                indexed.insert(
                    node.key,
                    (
                        rows.report,
                        rows.count as f32 * node.row_height + node.content_padding.y(),
                    ),
                );
            }
            for child in &node.children {
                collect(child, feeds, indexed);
            }
        }
        let mut next = BTreeMap::new();
        let mut indexed = BTreeMap::new();
        collect(root, &mut next, &mut indexed);
        for (key, (rows, leading)) in &next {
            if let Some((previous, before)) = self.feeds.get(key)
                && let Some((top, height)) = self.scroll.get_mut(key)
            {
                *top = rows.rebase(previous, *top, leading.top, before.top);
                *top = (*top).min((rows.length() + leading.y() - *height).max(0.0));
                if rows.0.report != 0 {
                    self.pending_feeds.retain(|action| action.target != *key);
                    let viewport = crate::FeedViewport {
                        offset: *top,
                        extent: rows.length() + leading.y(),
                        height: *height,
                    };
                    if self.feed_events.insert(*key, (rows.0.report, viewport))
                        != Some((rows.0.report, viewport))
                    {
                        self.pending_feeds
                            .push(viewport.action(*key, rows.0.report));
                    }
                }
            }
        }
        self.feed_events
            .retain(|key, _| next.contains_key(key) || indexed.contains_key(key));
        self.feeds = next;
        self.indexed_feeds = indexed;
    }

    pub fn scroll_list(&mut self, target: u64, top: f32, height: f32) -> bool {
        if !top.is_finite()
            || !height.is_finite()
            || height <= 0.0
            || !self.inputs.lists.contains(&target)
        {
            return false;
        }
        let viewport = (top.max(0.0), height);
        let changed = self.scroll.insert(target, viewport) != Some(viewport);
        if let Some((rows, padding)) = self.feeds.get(&target)
            && rows.0.report != 0
        {
            self.pending_feeds.retain(|action| action.target != target);
            let metrics = crate::FeedViewport {
                offset: viewport.0,
                extent: rows.length() + padding.y(),
                height,
            };
            if self.feed_events.insert(target, (rows.0.report, metrics))
                != Some((rows.0.report, metrics))
            {
                self.pending_feeds
                    .push(metrics.action(target, rows.0.report));
            }
        }
        if let Some(&(report, extent)) = self.indexed_feeds.get(&target)
            && report != 0
        {
            self.pending_feeds.retain(|action| action.target != target);
            let metrics = crate::FeedViewport {
                offset: viewport.0,
                extent,
                height,
            };
            if self.feed_events.insert(target, (report, metrics)) != Some((report, metrics)) {
                self.pending_feeds.push(metrics.action(target, report));
            }
        }
        changed
    }

    fn input_actions(&mut self, actions: Vec<Action>) -> Option<Vec<WindowCommand>> {
        if actions.is_empty() {
            return None;
        }
        let mut commands = Vec::new();
        for mut action in actions {
            action.window = self.view.window;
            action.route.clone_from(&self.view.route);
            self.scene.update(&mut self.model, &action, &mut commands);
        }
        Some(commands)
    }

    #[cfg(debug_assertions)]
    pub fn profile_present(&mut self, time_ms: f64, cost_ms: f64, mounted: usize) {
        if let Some(root) = self.commit_root.take() {
            self.inspector
                .observe_tree(self.view.window, &self.view.route, &root, time_ms);
            self.inspection_pending = Some((root, time_ms, cost_ms));
        }
        self.inspector.presented_dom(self.view.window, mounted);
        self.inspector.observe_duration(
            crate::devtools::TracePhase::WebUpdate,
            self.view.window,
            (time_ms - cost_ms).max(0.0),
            cost_ms,
        );
    }

    #[cfg(debug_assertions)]
    pub fn inspector_panel(&mut self) -> Node {
        self.inspector_window_panel(false)
    }

    #[cfg(debug_assertions)]
    pub fn inspector_window_panel(&mut self, detached: bool) -> Node {
        self.capture_inspection();
        self.inspector.window_panel(detached)
    }

    #[cfg(debug_assertions)]
    pub fn capture_inspection(&mut self) {
        if let Some((root, time_ms, cost_ms)) = self.inspection_pending.take() {
            self.inspector.capture(
                self.view.window,
                &self.view.route,
                &root,
                &self.model,
                time_ms,
                cost_ms,
            );
        }
    }

    #[cfg(debug_assertions)]
    pub fn inspector(&mut self) -> &mut crate::devtools::Inspector {
        &mut self.inspector
    }

    /// Apply a typed debug edit to the current component and window.
    #[cfg(all(debug_assertions, feature = "agent"))]
    pub fn agent_edit_hook(
        &mut self,
        component: &str,
        name: &str,
        value: &str,
    ) -> Result<(), String> {
        self.capture_inspection();
        self.inspector
            .agent_edit_hook(self.view.window, component, name, value, &mut self.model)
    }

    #[cfg(debug_assertions)]
    pub fn diagnostic_route(&self) -> &str {
        &self.view.route
    }

    #[cfg(debug_assertions)]
    pub fn inspect(&mut self, kind: ActionKind, action: u64, value: &str) -> bool {
        self.inspector
            .action(action, kind, value, &mut self.model)
            .is_some()
    }

    pub fn unmount(self) {
        self.scene.unmount(&self.model, &self.view);
    }
}

/// Deliver a browser event through the platform-neutral scene action handler.
pub fn dispatch(
    scene: &impl Scene,
    model: &mut Model,
    view: &View,
    target: u64,
    id: u64,
    kind: ActionKind,
    value: String,
) -> Vec<WindowCommand> {
    let mut action = Action::new(target, id, kind);
    action.window = view.window;
    action.route.clone_from(&view.route);
    action.value = value;
    let mut commands = Vec::new();
    scene.update(model, &action, &mut commands);
    commands
}
