use super::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    enum Draw {
        Fill(Color),
        RoundedClip(Rect, f32),
        Outline(Color),
    }

    #[derive(Default)]
    struct RecordingCanvas(Vec<Draw>);

    impl Canvas for RecordingCanvas {
        fn fill(&mut self, _: Rect, color: Color, _: f32) {
            self.0.push(Draw::Fill(color));
        }

        fn text(&mut self, _: Point, _: &str, _: &str, _: f32, _: bool, _: Color) {}

        fn measure_text(&mut self, _: &str, _: &str, _: f32, _: bool) -> f32 {
            0.0
        }

        fn image(&mut self, _: Rect, _: &str, _: crate::ImageFit) {}

        fn push_clip(&mut self, _: Rect) {}

        fn push_rounded_clip(&mut self, area: Rect, radius: f32) {
            self.0.push(Draw::RoundedClip(area, radius));
        }

        fn pop_clip(&mut self) {}

        fn stroke_path(&mut self, _: &[Point], _: f32, color: Color) {
            self.0.push(Draw::Outline(color));
        }
    }

    #[test]
    fn rounded_frame_stays_above_flush_children_and_inside_the_surface() {
        let border = Color::rgba(30, 50, 80, 255);
        let child_bg = Color::rgba(250, 150, 100, 255);
        let child = Node::view().width(80.0).height(64.0).background(child_bg);

        for frame in [
            Node::view(),
            Node::view().backdrop_blur(8.0),
            Node::scroll_view(),
        ] {
            let root = frame.radius(12.0).border(border).child(child.clone());
            let mut canvas = RecordingCanvas::default();
            Ui::new().paint(&root, Size::new(80.0, 64.0), &mut canvas);
            let inside = Draw::RoundedClip(Rect::new(1.0, 1.0, 78.0, 62.0), 11.0);
            let clip_index = canvas.0.iter().position(|draw| *draw == inside).unwrap();
            let child_index = canvas
                .0
                .iter()
                .position(|draw| *draw == Draw::Fill(child_bg))
                .unwrap();
            assert!(clip_index < child_index);
            assert_eq!(canvas.0.last(), Some(&Draw::Outline(border)));
        }
    }
}

impl Ui {
    #[cfg(all(debug_assertions, feature = "desktop"))]
    pub(crate) fn paint_overlay(
        &mut self,
        node: &Node,
        size: Size,
        bounds: Rect,
        canvas: &mut dyn Canvas,
    ) {
        canvas.push_clip(bounds);
        self.paint_frame(
            node,
            size,
            Edges {
                top: bounds.y,
                right: size.width - bounds.x - bounds.width,
                bottom: size.height - bounds.y - bounds.height,
                left: bounds.x,
            },
            canvas,
            true,
        );
        canvas.pop_clip();
    }

    #[cfg(all(debug_assertions, feature = "desktop"))]
    pub(crate) fn paint_inspected(
        &mut self,
        node: &Node,
        size: Size,
        canvas: &mut dyn Canvas,
        padding: Edges,
        highlight: Option<crate::devtools::Highlight<'_>>,
        pick: bool,
    ) {
        self.inspection_key = highlight.as_ref().map(|target| target.native_key);
        self.inspection_bounds = None;
        self.inspection_regions.begin(pick);
        self.paint_frame(node, size, padding, canvas, true);
        self.inspection_key = None;
        let (Some(target), Some((bounds, content, theme))) =
            (highlight, self.inspection_bounds.take())
        else {
            return;
        };
        let outline = ColorRole::InspectOutline.resolve(theme);
        let tint = ColorRole::InspectTint.resolve(theme);
        canvas.fill(bounds, tint, 0.0);
        if pick && content.visible() && content != bounds {
            let padding = ColorRole::Positive.resolve(theme).with_alpha(76);
            let right = content.x + content.width;
            let bottom = content.y + content.height;
            for band in [
                Rect::new(bounds.x, bounds.y, bounds.width, content.y - bounds.y),
                Rect::new(bounds.x, content.y, content.x - bounds.x, content.height),
                Rect::new(
                    right,
                    content.y,
                    bounds.x + bounds.width - right,
                    content.height,
                ),
                Rect::new(
                    bounds.x,
                    bottom,
                    bounds.width,
                    bounds.y + bounds.height - bottom,
                ),
            ] {
                if band.visible() {
                    canvas.fill(band, padding, 0.0);
                }
            }
        }
        let width = 2.0_f32.min(bounds.width);
        let height = 2.0_f32.min(bounds.height);
        for edge in [
            Rect::new(bounds.x, bounds.y, bounds.width, height),
            Rect::new(
                bounds.x,
                bounds.y + bounds.height - height,
                bounds.width,
                height,
            ),
            Rect::new(bounds.x, bounds.y, width, bounds.height),
            Rect::new(
                bounds.x + bounds.width - width,
                bounds.y,
                width,
                bounds.height,
            ),
        ] {
            canvas.fill(edge, outline, 0.0);
        }
        let label = format!(
            "{} · {:.0} × {:.0}",
            target.name, bounds.width, bounds.height
        );
        let label_width = (canvas.measure_text(&label, "", 11.0, true) + 14.0).min(size.width);
        let x = bounds.x.min(size.width - label_width);
        let y = (bounds.y - 23.0).clamp(0.0, (size.height - 22.0).max(0.0));
        canvas.push_clip(Rect::new(0.0, 0.0, size.width, size.height));
        canvas.fill(
            Rect::new(x, y, label_width, 22.0),
            ColorRole::Surface.resolve(theme),
            4.0,
        );
        canvas.text(
            Point::new(x + 7.0, y + 4.0),
            &label,
            "",
            11.0,
            true,
            ColorRole::Text.resolve(theme),
        );
        canvas.pop_clip();
    }
    pub fn paint(&mut self, node: &Node, size: Size, canvas: &mut dyn Canvas) {
        self.invalidate_layout();
        self.paint_frame(node, size, Edges::default(), canvas, false);
    }

    /// Measure the natural height of a view at a set width, excluding any open overlays.
    pub fn measure_content_height(node: &Node, width: f32, canvas: &mut dyn Canvas) -> f32 {
        let preparation = Preparation::for_node(node);
        let size = Size::new(width, crate::layout::UNBOUNDED);
        if !preparation.needs_tree {
            return crate::layout::measure(node, size, canvas).height;
        }
        let mut tree = crate::widgets::layers::LayerTree::split(node);
        let frame = Frame {
            now: 0,
            width,
            memoize_layout: preparation.disclosures || preparation.layout_transitions,
            pointer: None,
            hover_floor: 0,
            hover_scope: None,
            focused: None,
            pressed: None,
        };
        Visuals::default().prepare(
            &mut tree.body,
            &mut tree.entries,
            frame,
            false,
            &BTreeMap::new(),
            preparation
                .container_rules
                .then_some((Rect::new(0.0, 0.0, width, crate::layout::UNBOUNDED), canvas)),
        );
        crate::layout::measure(&tree.body, size, canvas).height
    }

    #[cfg(all(feature = "desktop", not(debug_assertions)))]
    pub(crate) fn paint_retained(&mut self, node: &Node, size: Size, canvas: &mut dyn Canvas) {
        self.paint_frame(node, size, Edges::default(), canvas, true);
    }

    pub(super) fn paint_frame(
        &mut self,
        node: &Node,
        size: Size,
        padding: Edges,
        canvas: &mut dyn Canvas,
        retained: bool,
    ) {
        #[cfg(debug_assertions)]
        {
            self.drawn = 0;
        }
        let new_tree = self.preparation.is_none();
        self.heroes.begin();
        self.sortable
            .begin_frame(node, new_tree, self.now, self.visuals.animations.reduced);
        let (board, board_changed) = self.sortable.board_view(node, new_tree);
        if board_changed {
            self.invalidate_layout();
        }
        let node = board.as_deref().unwrap_or(node);
        let new_tree = self.preparation.is_none();
        self.layout_cache.set_sort_order(self.sortable.projection());
        let preparation = *self
            .preparation
            .get_or_insert_with(|| Preparation::for_node(node));
        let frame = Frame {
            now: self.now,
            width: size.width,
            memoize_layout: preparation.disclosures || preparation.layout_transitions,
            pointer: self.pointer.filter(|_| self.menu.is_none()),
            hover_floor: self.pointer.map_or(0, |point| self.hover_order_at(point)),
            hover_scope: self.menu.is_none().then_some(preparation.foreground.hover),
            focused: self.focus,
            pressed: self
                .capture
                .as_ref()
                .filter(|capture| capture.detector.is_pressed())
                .map(|capture| capture.hit.key),
        };
        let inputs =
            (preparation.input_rules || preparation.viewport_rules || preparation.container_rules)
                .then(|| self.visuals.inputs(frame));
        let mut advanced_layout = false;
        if self.visuals.animations.layout_active
            && let Some((_, tree)) = self
                .prepared_tree
                .as_mut()
                .filter(|(before, _)| *before == inputs)
        {
            if let Some(tree) = Rc::get_mut(tree) {
                self.visuals.advance_layout(tree, self.now);
                advanced_layout = true;
            } else {
                self.prepared_tree = None;
            }
        }
        let cached = self
            .prepared_tree
            .as_ref()
            .filter(|(before, _)| *before == inputs)
            .map(|(_, tree)| tree.clone());
        let resolved = if preparation.needs_tree && cached.is_none() {
            self.prepared_tree = None;
            let mut tree = crate::widgets::layers::LayerTree::split(node);
            if new_tree {
                self.begin_lifecycle(&tree.body, &tree.entries);
            }
            self.visuals.prepare(
                &mut tree.body,
                &mut tree.entries,
                frame,
                retained && !preparation.layout_changes,
                &self.edits,
                preparation.container_rules.then_some((
                    Rect::new(0.0, 0.0, size.width, size.height).inset(padding),
                    canvas,
                )),
            );
            self.visuals.animations.end();
            let tree = Rc::new(tree);
            if retained && !self.visuals.animations.paint_active {
                self.prepared_tree = Some((inputs.clone(), tree.clone()));
            }
            Some(tree)
        } else {
            self.visuals.hover_areas.clear();
            if !advanced_layout {
                self.visuals.animations.active = false;
                self.visuals.animations.layout_active = false;
            }
            if cached.is_none() && new_tree {
                self.visuals.animations.begin();
                self.visuals.animations.end();
            }
            cached
        };
        self.layout_cache.layout_transition = self.visuals.animations.layout_active;
        self.layout_cache.enabled = retained && !preparation.layout_changes;
        let (area, visible_area) = self.keyboard_frame(size);
        self.hits.clear();
        self.accessibility.clear();
        self.component_frames.clear();
        self.video_frames.clear();
        self.input_regions.clear();
        self.paint_order = 0;
        self.paint_hover_floor = frame.hover_floor;
        self.visuals.hover_buttons.clear();
        #[cfg(feature = "webview")]
        self.web_frames.clear();
        self.cursor_regions.clear();
        let previous_ends = core::mem::take(&mut self.scroll_ends);
        self.flash_rows = 0;
        self.skeleton_visible = false;
        self.shaders.begin();
        let entries = resolved.as_ref().map_or(&[][..], |tree| &tree.entries);
        let body = resolved.as_ref().map_or(node, |tree| &tree.body);
        if new_tree {
            if preparation.disclosures {
                self.layout_cache.disclosures.sync(body, entries, self.now);
            } else {
                self.layout_cache.disclosures = crate::animation::Disclosures::default();
            }
        }
        self.layout_cache
            .disclosures
            .sample(self.now, self.visuals.animations.reduced);
        if new_tree {
            if resolved.is_none() {
                self.begin_lifecycle(body, entries);
            }
        } else {
            self.lifecycle.begin(
                None,
                self.now,
                self.visuals.animations.reduced,
                &self.scroll,
            );
        }
        self.layers
            .begin(entries, frame.hover_scope, preparation.foreground.modal);
        self.toast_timers.begin();
        self.scrollport = visible_area;
        self.preview_source = None;
        canvas.push_clip(visible_area);
        canvas.set_text_direction(false);
        self.paint_node(body, area.inset(padding), visible_area, 1, None, canvas);
        self.paint_layers(entries, visible_area, canvas);
        self.toast_timers.end();
        self.lifecycle.paint_exits(canvas, retained);
        self.paint_sort_overlay(canvas);
        self.heroes.paint(self.now, canvas);
        if let Some(menu) = &self.menu {
            menu.paint_backdrop(visible_area, self.now, canvas);
        }
        if let Some((node, bounds, path)) = self.preview_source.take()
            && let Some(menu) = &mut self.menu
        {
            let opacity = menu.opacity(self.now);
            let mut faded = Fade { canvas, opacity };
            let (preview, clip) = menu.preview_frame(bounds, visible_area, &mut faded);
            let previous = core::mem::replace(&mut self.painting_exit, true);
            faded.push_rounded_clip(clip, node.style.radius);
            self.paint_content(&node, preview, clip, path, None, &mut faded);
            faded.pop_clip();
            self.painting_exit = previous;
        } else if self.menu.as_ref().is_some_and(menu::State::has_preview) {
            self.menu = None;
        }
        if let Some(menu) = &mut self.menu {
            menu.paint(
                size,
                &mut Fade {
                    canvas,
                    opacity: menu.opacity(self.now),
                },
            );
        }
        canvas.pop_clip();
        self.shaders.end();
        self.scroll_end_events
            .retain(|event| self.scroll_ends.get(&event.target) == Some(&event.id));
        for (&key, &action) in &self.scroll_ends {
            if previous_ends.get(&key) != Some(&action) {
                self.scroll_end_events
                    .push(Action::new(key, action, ActionKind::ScrollEnd));
            }
        }
        let active = &self.hits[self.layers.focus_floor()..];
        if self.focus.is_some_and(|key| {
            !self.sortable.keeps_focus(key)
                && !active.iter().any(|hit| hit.key == key && hit.focusable)
        }) {
            self.focus = None;
        }
        if let Some(capture) = &mut self.capture {
            if let Some(hit) = active.iter().find(|hit| hit.key == capture.hit.key) {
                capture.hit.clone_from(hit);
            } else if let Some(key) = capture.scrolling {
                if !active
                    .iter()
                    .any(|hit| hit.key == key && hit.max_scroll > 0.0)
                {
                    self.capture = None;
                }
            } else if self.layers.focus_floor() != 0
                || capture.hit.key == 0
                || !capture.hit.gestures.contains(Gesture::PAN)
                || capture
                    .hit
                    .gesture_config
                    .is_some_and(|config| config.cancel_outside)
                || !has_mounted_pan(node, capture.hit.key)
            {
                self.capture = None;
            }
        }
        if self.scrollbar_drag.as_ref().is_some_and(|drag| {
            !active
                .iter()
                .any(|hit| hit.key == drag.key && hit.scrollbar.is_some())
        }) {
            self.scrollbar_drag = None;
        }
        self.pending_taps
            .retain(|key, _| active.iter().any(|hit| hit.key == *key));
        self.select_active
            .retain(|key, _| self.hits.iter().any(|hit| hit.key == *key));
        self.finish_keyboard_layout();
        // Style resolution uses the last painted geometry. Reconcile once more
        // when the current frame moves a surface under a stationary pointer.
        if preparation.pointer_surfaces || frame.hover_floor != 0 {
            let floor = frame.pointer.map_or(0, |point| self.hover_order_at(point));
            self.hover_redraw |= self
                .visuals
                .hover_buttons
                .iter()
                .any(|&order| (order >= frame.hover_floor) != (order >= floor));
            // A hover rule can change its own geometry. Reconcile moving surfaces
            // without continually toggling such a rule under a stationary pointer.
            if !preparation.layout_changes || new_tree || frame.hover_floor != floor {
                self.hover_redraw |= inputs.as_ref().is_some_and(|before| {
                    !before
                        .hovered
                        .iter()
                        .copied()
                        .eq(self.visuals.hovered(frame.pointer, floor))
                });
            }
            self.reconcile_hover_after_paint();
        }
        if self.file_pointer.is_some() {
            self.hover_redraw |= self.refresh_file_hover().1;
        }
    }

    fn begin_lifecycle(&mut self, body: &Node, entries: &[crate::widgets::layers::Entry]) {
        if self.lifecycle.needed()
            || lifecycle::has_tracks(body)
            || entries
                .iter()
                .any(|entry| lifecycle::has_tracks(&entry.node))
        {
            self.lifecycle.begin(
                Some((body, entries)),
                self.now,
                self.visuals.animations.reduced,
                &self.scroll,
            );
        }
    }

    pub(super) fn paint_node(
        &mut self,
        node: &Node,
        area: Rect,
        clip: Rect,
        path: u64,
        parent_scroll: Option<u64>,
        canvas: &mut dyn Canvas,
    ) {
        let mut area = area;
        area.x += node.style.translation.x;
        area.y += node.style.translation.y;
        let manages_keyboard = matches!(
            node.keyboard,
            Some(KeyboardLayout::Sticky(_) | KeyboardLayout::Dock(_))
        );
        if !self.painting_exit {
            match node.keyboard {
                Some(KeyboardLayout::Sticky(gap)) => area.y -= self.keyboard.overlap(area, gap),
                Some(KeyboardLayout::Dock(gap)) => {
                    area.height = (area.height - self.keyboard.overlap(area, gap)).max(0.0);
                }
                Some(KeyboardLayout::Chat(_)) => {
                    area.height = (area.height - self.keyboard.overlap(area, 0.0)).max(0.0);
                }
                None => {}
            }
        }
        let ancestor = self.animation_transform.unwrap_or(Affine::IDENTITY);
        let visible = area.intersection(clip);
        if !self.painting_exit && self.layers.allows_hover() && node.sortable.is_some() {
            self.sortable.record(
                node,
                ancestor.bounds(area),
                if visible.visible() {
                    ancestor.bounds(visible)
                } else {
                    Rect::default()
                },
                parent_scroll,
                self.right_to_left,
            );
        }
        if !visible.visible()
            && node.motion.is_none()
            && node.navigation.is_none()
            && node.toast.is_none()
            && !lifecycle::tracks(node)
            && !matches!(node.semantic, crate::Semantic::Tab { .. })
        {
            return;
        }
        let motion_path = lifecycle::path(node, path);
        let mut display = if self.painting_exit {
            lifecycle::Presentation::default()
        } else {
            let origin = if node
                .layout_motion
                .as_ref()
                .is_some_and(|layout| layout.viewport_relative)
            {
                Point::default()
            } else {
                self.layout_origin.delta(self.animation_scroll)
            };
            self.lifecycle.present(
                node,
                motion_path,
                area,
                origin,
                self.sortable.layout_revision(node),
            )
        };
        if display.waiting {
            return;
        }
        let mut opacity = node.style.opacity * display.pose.opacity * display.opacity;
        let mut transform = Affine::pose(display.pose, area).then(display.geometry);
        if let Some(motion) = &node.motion {
            let pose = motion.presentation;
            opacity *= pose.opacity;
            transform = Affine::pose(pose, area).then(transform);
        }
        if !self.painting_exit
            && let Some(spec) = node.hero
        {
            let transform = transform.then(ancestor);
            let bounds = transform.bounds(area);
            let clip = bounds.intersection(ancestor.bounds(clip));
            if self.heroes.observe(
                node,
                spec,
                super::hero::Geometry {
                    bounds,
                    clip,
                    content: transform.bounds(area.inset(node.style.padding)),
                    radius: node.style.radius,
                    opacity,
                },
                self.now,
                self.visuals.animations.reduced,
                self.right_to_left,
                canvas,
            ) {
                return;
            }
        }
        if !self.painting_exit && node.sortable.is_some() {
            self.sortable
                .record_presentation(node, transform.then(ancestor).bounds(area));
        }
        let previous_direction = self.right_to_left;
        #[cfg(feature = "i18n")]
        let direction = node
            .reading_direction
            .map_or(previous_direction, |direction| {
                direction == crate::i18n::TextDirection::Rtl
            });
        #[cfg(not(feature = "i18n"))]
        let direction = previous_direction;
        if !self.painting_exit
            && node.exiting.is_some()
            && transform.bounds(area).intersection(clip).visible()
        {
            display.toast_progress = node
                .toast
                .map(|timer| self.toast_timers.progress(node.key, timer));
            self.lifecycle.remember(
                node,
                motion_path,
                (area, clip, ancestor),
                direction,
                display,
            );
        }
        if opacity <= 0.0 {
            return;
        }
        if let crate::Semantic::DisclosureIndicator { panel, .. } = node.semantic {
            let fraction = self.layout_cache.disclosures.fraction(panel).unwrap_or(0.0);
            let start = if direction { 180.0 } else { 0.0 };
            let degrees = start + (90.0 - start) * fraction;
            transform = Affine::pose(crate::Pose::IDENTITY.rotate(degrees), area).then(transform);
        }
        let has_transform = transform != Affine::IDENTITY;
        if has_transform {
            canvas.push_clip(clip);
        }
        let transformed = has_transform && canvas.push_transform(transform);
        let mut paint_clip = clip;
        if transformed {
            self.animation_transform = Some(transform.then(ancestor));
            if let Some(inverse) = transform.inverse() {
                paint_clip = inverse.bounds(clip);
            }
        } else if has_transform {
            area = transform.bounds(area);
        }
        let parent_depth = self.navigation.len();
        let path = node.global.map_or(path, crate::GlobalId::path);
        let path = if let Some(frame) = &node.navigation {
            self.navigation.push((frame.stack, frame.active));
            self.screen_widgets.retain(|key, scopes| {
                let retired = scopes.iter().any(|(stack, screen)| {
                    *stack == frame.stack && frame.live.binary_search(screen).is_err()
                });
                if retired {
                    self.edits.remove(key);
                    self.scroll.remove(key);
                    self.anchored_rows.remove(key);
                    self.feed_positions.remove(key);
                    self.feed_events.remove(key);
                    self.sticky_offsets.remove(key);
                    self.reveal_ranges.remove(key);
                }
                !retired
            });
            screen_path(frame)
        } else {
            path
        };
        self.paint_order += 1;
        let previous_inert = self.painting_inert;
        self.painting_inert |= node.inert;
        let previous_hits = self.hits.len();
        let previous_cursor_regions = self.cursor_regions.len();
        let previous_regions = self.input_regions.len();
        let input_boundary = (node.scroll_boundary || node.pointer_surface.is_some())
            && !self.painting_inert
            && !self.painting_exit
            && area.intersection(paint_clip).visible();
        if input_boundary {
            self.input_regions.push(InputRegion {
                area,
                clip: paint_clip,
                start: previous_hits,
                end: previous_hits,
                cursor_start: previous_cursor_regions,
                order: self.paint_order,
                surface: node.pointer_surface.map(|id| SurfaceAction {
                    key: visual::key(node, path),
                    id,
                }),
            });
        }
        let parent_scroll = if input_boundary { None } else { parent_scroll };
        let previous_cursor = self.paint_cursor;
        if let Some(cursor) = node.style.cursor.or_else(|| node.default_cursor()) {
            self.paint_cursor = if cursor == Cursor::Auto {
                node.default_cursor().unwrap_or_default()
            } else {
                cursor
            };
        }
        if direction != previous_direction {
            self.right_to_left = direction;
            canvas.set_text_direction(direction);
        }
        let previous_origin = core::mem::replace(
            &mut self.layout_origin,
            Point::new(
                area.x + self.animation_scroll.x,
                area.y + self.animation_scroll.y,
            ),
        );
        let placeholder =
            !self.painting_exit && self.sortable.placeholder(node, area, paint_clip, canvas);
        let access_parent = self.accessibility_parent;
        let access_collapsed = self.accessibility_collapsed;
        if !placeholder
            && !self.painting_exit
            && !self.painting_inert
            && self.layers.allows_accessibility()
        {
            let frame = area.intersection(paint_clip);
            let frame = self
                .animation_transform
                .map_or(frame, |transform| transform.bounds(frame));
            self.project_accessibility(node, visual::key(node, path), frame);
            if let crate::Semantic::VideoSurface(player) = node.semantic
                && frame.visible()
                && self.menu.is_none()
            {
                let area = self
                    .animation_transform
                    .map_or(area, |transform| transform.bounds(area));
                self.video_frames.insert(player, (area, frame));
            }
        }
        if !placeholder && opacity < 1.0 {
            self.paint_content(
                node,
                area,
                paint_clip,
                path,
                parent_scroll,
                &mut Fade { canvas, opacity },
            );
        } else if !placeholder {
            self.paint_content(node, area, paint_clip, path, parent_scroll, canvas);
        }
        self.accessibility_parent = access_parent;
        self.accessibility_collapsed = access_collapsed;
        if input_boundary {
            self.input_regions[previous_regions].end = self.hits.len();
        }
        self.layout_origin = previous_origin;
        self.paint_cursor = previous_cursor;
        if !self.painting_exit
            && !node.inert
            && let Some(timer) = node.toast
        {
            let bounds = if transformed {
                transform.then(ancestor).bounds(area)
            } else {
                ancestor.bounds(area)
            };
            self.toast_timers
                .paint(node.key, timer, bounds, &self.hits[previous_hits..]);
        }
        if node.inert {
            self.hits.truncate(previous_hits);
            self.input_regions.truncate(previous_regions);
            self.cursor_regions.truncate(previous_cursor_regions);
        }
        if manages_keyboard {
            let scope = visual::key(node, path);
            for hit in &mut self.hits[previous_hits..] {
                hit.keyboard_scope.get_or_insert(scope);
            }
        }
        if transformed {
            for region in &mut self.input_regions[previous_regions..] {
                region.area = transform.bounds(region.area);
                region.clip = transform.bounds(region.clip).intersection(clip);
            }
            for hit in &mut self.hits[previous_hits..] {
                hit.area = transform.bounds(hit.area);
                hit.clip = transform.bounds(hit.clip).intersection(clip);
                if let Some(bar) = &mut hit.scrollbar {
                    bar.transform(transform);
                }
                for line in &mut hit.lines {
                    for (_, x) in &mut line.positions {
                        *x = transform.point(Point::new(*x, line.y)).x;
                    }
                    line.y = transform.point(Point::new(area.x, line.y)).y;
                }
                for (bounds, _) in &mut hit.images {
                    *bounds = transform.bounds(*bounds);
                }
            }
            self.animation_transform = (ancestor != Affine::IDENTITY).then_some(ancestor);
            canvas.pop_transform();
        }
        if has_transform {
            canvas.pop_clip();
        }
        if self.right_to_left != previous_direction {
            self.right_to_left = previous_direction;
            canvas.set_text_direction(previous_direction);
        }
        self.painting_inert = previous_inert;
        self.navigation.truncate(parent_depth);
    }

    pub(super) fn paint_exit_snapshot(
        &mut self,
        node: &Node,
        area: Rect,
        clip: Rect,
        path: u64,
        opacity: f32,
        canvas: &mut dyn Canvas,
    ) {
        let opacity = opacity * node.style.opacity;
        if opacity >= 1.0 {
            self.paint_content(node, area, clip, path, None, canvas);
            return;
        }
        let mut faded = Fade { canvas, opacity };
        self.paint_content(node, area, clip, path, None, &mut faded);
    }

    fn paint_content(
        &mut self,
        node: &Node,
        area: Rect,
        clip: Rect,
        path: u64,
        parent_scroll: Option<u64>,
        canvas: &mut dyn Canvas,
    ) {
        let visible = area.intersection(clip);
        let offscreen = !visible.visible();
        if offscreen && !matches!(node.semantic, crate::Semantic::Tab { .. }) {
            return;
        }
        #[cfg(debug_assertions)]
        if !offscreen {
            self.drawn += 1;
        }
        let key = visual::key(node, path);
        if !self.painting_exit && self.menu.as_ref().is_some_and(|menu| menu.previews(key)) {
            self.preview_source = Some((node.clone(), area, path));
            return;
        }
        let screen_visible = self
            .animation_transform
            .map_or(visible, |value| value.bounds(visible));
        self.layers
            .anchor(key, screen_visible, self.paint_order, !self.painting_inert);
        #[cfg(feature = "webview")]
        if let Some(view) = &node.web_view {
            if !self.painting_exit
                && self.layers.allows_hover()
                && !self.painting_inert
                && self.menu.is_none()
            {
                let bounds = self
                    .animation_transform
                    .map_or(area, |value| value.bounds(area));
                self.web_frames.insert(key, (bounds, screen_visible));
            }
            if !self.painting_exit && canvas.web_view_ready(key, view) {
                return;
            }
            if node.children.is_empty() && !view.is_document() {
                let theme = node.style.theme.unwrap_or_default();
                let label = "Open in browser";
                let fallback = Node::link()
                    .href(view.source())
                    .accessible_name(label)
                    .theme(theme)
                    .padding_xy(12.0, 0.0)
                    .radius(8.0)
                    .background(ColorRole::Control.resolve(theme))
                    .enabled(node.enabled && !node.inert)
                    .child(
                        Node::label()
                            .text(label)
                            .color(ColorRole::Text.resolve(theme)),
                    );
                let button =
                    Rect::new(area.x, area.y, area.width.min(172.0), area.height.min(38.0));
                self.paint_node(&fallback, button, clip, path, parent_scroll, canvas);
                return;
            }
        }
        if !self.painting_inert
            && !self.painting_exit
            && self.layers.allows_hover()
            && node
                .style
                .rules
                .iter()
                .any(|rule| rule.when.0 & crate::When::HOVER.0 != 0)
        {
            self.visuals.hover_areas.insert(
                key,
                visual::HoverArea {
                    bounds: screen_visible,
                    order: self.paint_order,
                },
            );
        }
        let inner = area.inset(node.style.layout_padding());
        let style = &node.style;
        let theme = style.theme.unwrap_or_default();
        #[cfg(all(debug_assertions, feature = "desktop"))]
        if !self.painting_exit && !offscreen && style.opacity > 0.0 {
            if self.inspection_key == Some(key) {
                let content = self
                    .animation_transform
                    .map_or(inner, |value| value.bounds(inner));
                self.inspection_bounds =
                    Some((screen_visible, screen_visible.intersection(content), theme));
            }
            if self.inspection_regions.enabled() {
                let frame = self
                    .animation_transform
                    .map_or(area, |value| value.bounds(area));
                self.inspection_regions
                    .record(Some(key), screen_visible, frame);
            }
        }
        let is_edit = matches!(node.kind, NodeKind::Input | NodeKind::TextArea);
        let overflow_x = style.utility.overflow_x.scrolls();
        let overflow_y = style.utility.overflow_y.scrolls();
        let is_scroll = matches!(node.kind, NodeKind::FlashList | NodeKind::VirtualRows)
            || (node.kind == NodeKind::ScrollView
                && !matches!(
                    (style.utility.overflow_x, style.utility.overflow_y),
                    (
                        crate::style::Overflow::Hidden | crate::style::Overflow::Clip,
                        crate::style::Overflow::Hidden | crate::style::Overflow::Clip
                    )
                ))
            || (node.kind == NodeKind::Container && (overflow_x || overflow_y));
        if (is_edit || is_scroll || node.sticky.is_some()) && !self.navigation.is_empty() {
            self.screen_widgets
                .entry(key)
                .or_insert_with(|| self.navigation.clone());
        }
        let is_button = node.kind == NodeKind::Pressable;
        let drawing_control = node.drawing.is_some() && node.action != 0;
        let pointer_hit = !self.painting_exit
            && node.enabled
            && (is_edit
                || is_button
                || drawing_control
                || is_scroll
                || node.kind == NodeKind::GestureDetector
                || (node.gestures != Gesture::NONE && node.gestures != Gesture::HOVER)
                || node.pointer_action != 0
                || node.menu.is_some()
                || node.window_drag);
        let hover_hit =
            !self.painting_exit && node.enabled && node.gestures.contains(Gesture::HOVER);
        let interactive = pointer_hit || hover_hit;
        if !self.painting_exit
            && !offscreen
            && (is_edit || pointer_hit || style.cursor.is_some() || style.background.a != 0)
        {
            self.cursor_regions
                .push((screen_visible, self.paint_cursor));
        }
        let focused = self.focus == Some(key);
        let file_over = !self.painting_inert
            && !self.painting_exit
            && node.file_drop.is_some()
            && self.file_hover == Some(key);
        let mut background = if file_over {
            ColorRole::Selection.resolve(theme)
        } else {
            style.background
        };
        if node.kind == NodeKind::Skeleton && !self.visuals.animations.reduced {
            self.skeleton_visible = true;
            let phase = (self.now % 1200) as f32 / 600.0 - 1.0;
            background = background.mix(ColorRole::Text.resolve(theme), (1.0 - phase.abs()) * 0.09);
        }
        let mut sheen = 1.0;
        let hovered_button = is_button
            && node.enabled
            && !self.painting_inert
            && !self.painting_exit
            && self.layers.allows_hover()
            && self.pointer.is_some_and(|p| screen_visible.contains(p));
        if hovered_button {
            self.visuals.hover_buttons.push(self.paint_order);
        }
        if hovered_button && self.paint_order >= self.paint_hover_floor {
            let pressed = self
                .capture
                .as_ref()
                .is_some_and(|c| c.hit.key == key && c.detector.is_pressed());
            let state = if pressed {
                sheen = 0.75;
                crate::When::PRESSED
            } else {
                sheen = 1.28;
                crate::When::HOVER
            };
            if !style.rules.iter().any(|rule| {
                rule.property == crate::Property::Background && rule.when.0 & state.0 != 0
            }) {
                background =
                    background.mix(theme.palette().text, if pressed { 0.20 } else { 0.09 });
            }
        }
        if is_button && !node.enabled && !node.loading {
            background.a /= 2;
        }
        let uses_parent_focus = matches!(
            node.semantic,
            crate::Semantic::PinInput { .. } | crate::Semantic::DisclosureTrigger { .. }
        );
        let frame_focused = matches!(node.semantic,
            crate::Semantic::DisclosureFrame { trigger } if self.focus == Some(trigger));
        let border = if file_over
            || frame_focused
            || focused
                && !uses_parent_focus
                && !node.style.rules.iter().any(|rule| {
                    rule.property == crate::Property::Border
                        && rule.when.0 & crate::When::FOCUS.0 != 0
                }) {
            ColorRole::Focus.resolve(theme)
        } else {
            style.frame_color()
        };
        let radius = style.radius.min(area.width.min(area.height) / 2.0);
        let border_inset = style
            .utility
            .border_width
            .unwrap_or_else(|| {
                if border.a != 0 {
                    outline_width(area)
                } else {
                    0.0
                }
            })
            .min(area.width.min(area.height) * 0.5);
        let border = if border_inset > 0.0 {
            border
        } else {
            Color::TRANSPARENT
        };
        if !offscreen {
            frame_effects::paint(style, area, radius, false, canvas);
        }
        let rounded_content = area.inset(Edges::all(border_inset));
        let content_radius = (radius - border_inset).max(0.0);
        // Clip the contents inside the frame and paint rounded/blurred frames
        // over their contents. An edge-to-edge child can otherwise erase the rim.
        let mut outline = (border.a != 0 && (radius > 0.0 || style.blur > 0.0)).then_some(border);
        if offscreen {
            // Scrollable tabs still participate in roving focus outside the visible strip.
        } else if style.blur > 0.0 {
            canvas.push_clip(visible);
            if style.blur_fade {
                canvas.backdrop_blur_fade(area, style.blur, style.radius);
                if background.a != 0 {
                    canvas.fill(area, background, style.radius);
                }
            } else {
                canvas.backdrop_blur(area, style.blur, style.radius, background);
            }
            canvas.pop_clip();
        } else if outline.is_none() && border.a == u8::MAX && background.a == u8::MAX {
            canvas.fill(area, border, style.radius);
            canvas.fill(
                area.inset(Edges::all(border_inset)),
                background,
                (style.radius - border_inset).max(0.0),
            );
        } else {
            if background.a != 0 {
                canvas.fill(area, background, style.radius);
            }
            if outline.is_none() && border.a != 0 {
                paint_outline_width(area, border, style.radius, border_inset, canvas);
            }
        }
        if !offscreen && let Some(gradient) = &node.gradient {
            canvas.push_clip(visible);
            canvas.linear_gradient(
                area.inset(Edges::all(border_inset)),
                (style.radius - border_inset).max(0.0),
                gradient.paint(),
            );
            canvas.pop_clip();
        }
        if !offscreen && let Some(&material) = node.shader.as_deref() {
            let mut material = material;
            if material.effect == crate::shader::Effect::Sheen {
                material.strength *= sheen;
            }
            if self.visuals.animations.reduced || self.painting_exit {
                material.speed = 0.0;
            }
            let inset = border_inset;
            let (instance, seconds) =
                self.shaders
                    .time(key, material.effect, material.speed, self.now);
            canvas.push_clip(visible);
            let status = canvas.shade(
                area.inset(Edges::all(inset)),
                (style.radius - inset).max(0.0),
                material,
                instance,
                seconds,
                1.0,
            );
            canvas.pop_clip();
            self.shaders.painted(status, material.speed);
        }
        if let Some(timer) = node.toast {
            toast::paint_edge(
                canvas,
                area,
                visible,
                style.radius,
                timer.tint.resolve(theme),
                self.toast_timers.progress(node.key, timer),
            );
        }
        if let Some(ring) = node.ring {
            let (offset, fraction) = if let Some(target) = style.progress {
                let fraction = if self.painting_exit {
                    target
                } else {
                    self.lifecycle
                        .scalar(node, path, f64::from(target), None, ring.options, true)
                        as f32
                };
                (0.0, fraction.clamp(0.0, 1.0))
            } else {
                self.lifecycle.untracked_ring(node, path);
                let motion =
                    !self.painting_exit && !ring.options.immediate(self.visuals.animations.reduced);
                self.lifecycle.active |= motion;
                (
                    if motion {
                        (self.now % 1_250) as f32 / 1_250.0
                    } else {
                        0.0
                    },
                    0.26,
                )
            };
            canvas.push_clip(visible);
            ring.paint(inner, style.foreground, theme, offset, fraction, canvas);
            canvas.pop_clip();
        } else if node.kind == NodeKind::Progress {
            let reduced = self.visuals.animations.reduced;
            let motion = !reduced && (node.loading || style.progress.is_none());
            self.visuals.animations.active |= motion;
            let fill = if let Some(value) = style.progress {
                Rect::new(area.x, area.y, area.width * value, area.height)
            } else {
                let offset = if reduced {
                    0.36
                } else {
                    (self.now % 1_500) as f32 / 1_500.0 * 1.28 - 0.28
                };
                Rect::new(
                    area.x + area.width * offset,
                    area.y,
                    area.width * 0.28,
                    area.height,
                )
            };
            let fill = if self.right_to_left {
                Rect::new(
                    area.x + area.width - (fill.x - area.x) - fill.width,
                    fill.y,
                    fill.width,
                    fill.height,
                )
            } else {
                fill
            };
            canvas.push_clip(visible);
            canvas.push_rounded_clip(rounded_content, content_radius);
            canvas.fill(fill, style.foreground, style.radius);
            if node.loading || style.progress.is_none() {
                stripes(
                    canvas,
                    fill,
                    visible,
                    style.radius,
                    if motion { self.now } else { 0 },
                    ColorRole::ProgressStripe.resolve(theme),
                );
            }
            canvas.pop_clip();
            canvas.pop_clip();
        } else if is_button && node.loading {
            let motion = !self.visuals.animations.reduced;
            self.visuals.animations.active |= motion;
            stripes(
                canvas,
                area,
                visible,
                style.radius,
                if motion { self.now } else { 0 },
                ColorRole::ProgressStripe.resolve(theme),
            );
        }
        if is_button
            && style.ripple.a != 0
            && let Some(ripple) = self.ripples.get(&key)
        {
            ripple.paint(area, visible, node, self.now, canvas);
        }
        let dual_axis = node.kind == NodeKind::Container && overflow_x && overflow_y;
        let scroll_axis =
            if dual_axis || matches!(node.kind, NodeKind::FlashList | NodeKind::VirtualRows) {
                Axis::Vertical
            } else if overflow_x != overflow_y {
                if overflow_x {
                    Axis::Horizontal
                } else {
                    Axis::Vertical
                }
            } else {
                style.direction.axis()
            };
        let mut hit = Hit {
            key,
            action: node.action,
            kind: if is_scroll && node.kind == NodeKind::Container {
                NodeKind::ScrollView
            } else {
                node.kind
            },
            semantic: node.semantic,
            area,
            clip,
            gestures: node.gestures,
            passive_hover: hover_hit && !pointer_hit,
            gesture_config: node.gesture_config,
            gesture_bindings: node.gesture_bindings.clone(),
            pointer_action: node.pointer_action,
            text_shortcuts: node
                .indexed_rows
                .map_or((0, 0), |rows| (rows.copy, rows.select_all)),
            sort_handle: match node.sortable.as_deref() {
                Some(crate::dnd::Role::Handle { group, item }) => Some((*group, *item)),
                _ => None,
            },
            scroll: parent_scroll,
            max_scroll: 0.0,
            scroll_extent: 0.0,
            scroll_axis,
            axis_only: false,
            scrollbar: None,
            keyboard_scope: None,
            right_to_left: self.right_to_left,
            item: node.action_item,
            link: (node.semantic == crate::Semantic::Link && !node.href.is_empty())
                .then(|| node.href.clone()),
            focusable: is_edit
                || is_button
                || drawing_control
                || (is_scroll
                    && (node.scroll_end_action != 0
                        || node.semantic == crate::Semantic::TableBody
                        || overflow_x
                        || overflow_y
                        || node.reveal.is_some()
                        || node.scrollbar == ScrollbarVisibility::Always
                        || node
                            .indexed_rows
                            .is_some_and(|rows| rows.copy != 0 || rows.select_all != 0))),
            auto_grow: node.growth().is_some(),
            read_only: node.input_options.is_some_and(|input| input.read_only),
            masked_input: node.masked_input(),
            #[cfg(all(feature = "desktop", any(target_os = "ios", target_os = "android")))]
            input_kind: node
                .input_options
                .map_or(crate::InputKind::Text, |input| input.kind),
            choice: node.choice,
            file_drop: node.file_drop.clone(),
            lines: Vec::new(),
            images: Vec::new(),
            context_menu: node.menu.clone().map(|menu| (menu, theme)),
            window_drag: node.window_drag,
            window_control: node.window_control,
            ripple: style.ripple.a != 0,
            drawing: node.drawing.as_ref().map(|drawing| {
                drawing.viewport(
                    self.animation_transform
                        .map_or(inner, |transform| transform.bounds(inner)),
                )
            }),
        };
        if offscreen {
            if interactive {
                self.hits.push(hit);
            }
            return;
        }

        if is_scroll {
            let scrollport = self.keyboard.scrollport(key, scroll_axis, inner);
            let inner = node
                .scrollbar
                .content_bounds(scrollport, scroll_axis, self.right_to_left);
            let padding = if node.reveal.is_none() {
                node.content_padding
            } else {
                Edges::default()
            };
            let padded = inner.inset(padding);
            let reveal = node.reveal.map(|spec| {
                reveal::Reveal::measure(node, spec, inner, key, &mut self.layout_cache, canvas)
            });
            let mut width = inner.width;
            let mut inline_scroll = None;
            if dual_axis {
                let content = self.layout_cache.content_size(
                    key,
                    node,
                    Size::new(padded.width, UNBOUNDED),
                    canvas,
                    |layout, available| layout.content_size(node, available),
                );
                width = width.max(content.width + padding.x());
                if width > inner.width {
                    let channel = child_path(key, usize::MAX - 1);
                    let bounds = ScrollBounds {
                        max: width - inner.width,
                        extent: inner.width,
                    };
                    let position = self.scroll.entry(channel).or_default();
                    position.fit(bounds);
                    let bar = Scrollbar::new(
                        inner,
                        Axis::Horizontal,
                        width,
                        position.offset / bounds.max,
                        0.0,
                        self.right_to_left,
                        node.scrollbar,
                    );
                    let expanded = self.scrollbar_hover == Some(channel)
                        || self
                            .scrollbar_drag
                            .as_ref()
                            .is_some_and(|drag| drag.key == channel);
                    let opacity = if node.scrollbar == ScrollbarVisibility::Always || expanded {
                        1.0
                    } else {
                        position.indicator(self.now)
                    };
                    let mut inline_hit = hit.clone();
                    inline_hit.key = channel;
                    inline_hit.action = 0;
                    inline_hit.focusable = false;
                    inline_hit.scroll_axis = Axis::Horizontal;
                    inline_hit.axis_only = true;
                    inline_hit.max_scroll = bounds.max;
                    inline_hit.scroll_extent = inner.width;
                    inline_hit.scrollbar = bar;
                    inline_hit.scroll = Some(key);
                    inline_scroll = Some((inline_hit, position.offset, bar, opacity, expanded));
                }
            }
            let virtual_size = if let Some(reveal) = reveal {
                Size::new(inner.width, reveal.length())
            } else if matches!(node.kind, NodeKind::FlashList | NodeKind::VirtualRows) {
                let length = if node.kind == NodeKind::FlashList {
                    node.count
                } else {
                    node.indexed_rows
                        .map_or(node.children.len(), |rows| rows.count)
                };
                let height = node
                    .anchored_rows
                    .as_ref()
                    .map_or(length as f32 * node.row_height, |rows| rows.length());
                Size::new(inner.width, height)
            } else {
                self.layout_cache.content_size(
                    key,
                    node,
                    match scroll_axis {
                        Axis::Vertical => Size::new((width - padding.x()).max(0.0), UNBOUNDED),
                        Axis::Horizontal => Size::new(UNBOUNDED, padded.height),
                    },
                    canvas,
                    |measure, available| measure.content_size(node, available),
                )
            };
            let (length, viewport) = match scroll_axis {
                Axis::Vertical => (
                    virtual_size.height + padding.y() + self.keyboard.bottom_padding(key),
                    inner.height,
                ),
                Axis::Horizontal => (virtual_size.width + padding.x(), inner.width),
            };
            hit.max_scroll = (length - viewport).max(0.0);
            hit.scroll_extent = viewport;
            let profile = self.motion_profile();
            let first_layout = !self.scroll.contains_key(&key);
            let position = self.scroll.entry(key).or_default();
            if first_layout && let Some(rows) = node.indexed_rows {
                position.offset = rows.initial;
            }

            if let Some(rows) = &node.anchored_rows {
                if let Some((previous, leading)) = self.anchored_rows.get(&key) {
                    let rebased = rows.rebase(previous, position.offset, padding.top, *leading);
                    if rebased != position.offset {
                        position.offset = rebased;
                        position.stop();
                    }
                }
                self.anchored_rows.insert(key, (rows.clone(), padding.top));
            } else {
                self.anchored_rows.remove(&key);
            }
            let snap_travel = reveal
                .filter(|_| node.reveal.is_some_and(|spec| spec.snap))
                .map_or(0.0, |reveal| reveal.geometry.travel);
            position.set_snap(snap_travel, self.visuals.animations.reduced);
            if let Some(reveal) = reveal
                && let Some(previous) = self.reveal_ranges.insert(key, reveal.geometry.travel)
                && previous != reveal.geometry.travel
                && !self
                    .capture
                    .as_ref()
                    .is_some_and(|capture| capture.scrolling == Some(key))
            {
                position.rebase_reveal(previous, reveal.geometry.travel, self.now);
            }
            if matches!(node.semantic, crate::Semantic::ListBox { .. }) {
                select::reveal_active(
                    node,
                    key,
                    padded.width,
                    viewport,
                    &mut position.offset,
                    &mut self.select_active,
                    canvas,
                );
            }
            let max_scroll = hit.max_scroll;
            let bounds = ScrollBounds {
                max: max_scroll,
                extent: viewport,
            };
            if let Some(KeyboardLayout::Chat(behavior)) = node.keyboard {
                position.anchor_chat(bounds, behavior);
            }
            position.fit(bounds);
            if let Some(offset) =
                self.keyboard
                    .scroll_offset(key, hit.area.y, inner.intersection(clip))
                && offset > position.offset
            {
                position.stop();
                position.offset = offset.min(max_scroll);
                position.reveal(self.now);
            }
            let offset = position.offset;
            let report = node.anchored_rows.as_ref().map_or_else(
                || node.indexed_rows.map_or(0, |rows| rows.report),
                |rows| rows.0.report,
            );
            if interactive && report != 0 {
                let viewport = crate::FeedViewport {
                    offset,
                    extent: length,
                    height: viewport,
                };
                if self.feed_positions.insert(key, (report, viewport)) != Some((report, viewport)) {
                    self.feed_events.insert(key, viewport.action(key, report));
                }
            }
            let rubber = position.translation(profile, viewport);
            let amount = offset + rubber;
            let stretch = position.stretch(profile, viewport);
            let expanded = self.scrollbar_hover == Some(key)
                || self
                    .scrollbar_drag
                    .as_ref()
                    .is_some_and(|drag| drag.key == key);
            let held = self
                .capture
                .as_ref()
                .is_some_and(|capture| capture.scrolling == Some(key));
            let always = node.scrollbar == ScrollbarVisibility::Always;
            let indicator = if always || expanded || held {
                1.0
            } else {
                position.indicator(self.now)
            };
            let content_clip = clip.intersection(inner);
            let scrollbar = Scrollbar::new(
                scrollport,
                scroll_axis,
                length,
                if max_scroll > 0.0 {
                    offset / max_scroll
                } else {
                    0.0
                },
                rubber,
                self.right_to_left,
                node.scrollbar,
            );
            hit.scrollbar = scrollbar;
            if interactive
                && node.scroll_end_action != 0
                && offset >= max_scroll
                && content_clip.visible()
            {
                let reached = match scroll_axis {
                    Axis::Vertical => {
                        inner.y + length - offset <= content_clip.y + content_clip.height + 0.5
                    }
                    Axis::Horizontal if self.right_to_left => {
                        inner.x + inner.width - length + offset >= content_clip.x - 0.5
                    }
                    Axis::Horizontal => {
                        inner.x + length - offset <= content_clip.x + content_clip.width + 0.5
                    }
                };
                if reached {
                    self.scroll_ends.insert(key, node.scroll_end_action);
                }
            }
            if interactive {
                if let Some(reveal) = reveal {
                    hit.area = reveal.panel_bounds(amount);
                }
                self.hits.push(hit);
            }
            let inline_offset = inline_scroll
                .as_ref()
                .map_or(0.0, |(_, offset, _, _, _)| *offset);
            let inline_key = inline_scroll.as_ref().map(|(hit, _, _, _, _)| hit.key);
            if interactive && let Some((hit, ..)) = &inline_scroll {
                self.hits.push(hit.clone());
            }
            let outer_scrollport = core::mem::replace(&mut self.scrollport, content_clip);
            let previous_scroll = self.animation_scroll;
            match scroll_axis {
                Axis::Horizontal => self.animation_scroll.x += amount,
                Axis::Vertical => {
                    self.animation_scroll.y += amount;
                    self.animation_scroll.x += inline_offset;
                }
            }
            if radius > 0.0 {
                canvas.push_rounded_clip(rounded_content, content_radius);
            }
            canvas.push_clip(content_clip);
            if stretch != 0.0 {
                let mirrored = self.right_to_left && scroll_axis == Axis::Horizontal;
                let anchor = if (stretch < 0.0) != mirrored {
                    Point::new(inner.x, inner.y)
                } else {
                    Point::new(inner.x + inner.width, inner.y + inner.height)
                };
                let scale = 1.0 + stretch.abs();
                match scroll_axis {
                    Axis::Vertical => canvas.push_scale(anchor, 1.0, scale),
                    Axis::Horizontal => canvas.push_scale(anchor, scale, 1.0),
                }
            }
            if let Some(reveal) = reveal {
                self.paint_reveal(
                    node,
                    reveal,
                    path,
                    interactive.then_some(key).or(parent_scroll),
                    (offset, amount),
                    canvas,
                );
            } else if node.kind == NodeKind::FlashList {
                let rows = Rect::new(padded.x, inner.y, padded.width, inner.height);
                self.paint_list(node, rows, content_clip, key, amount - padding.top, canvas);
            } else if node.kind == NodeKind::VirtualRows {
                let row_offset = amount - padding.top;
                let rows = node.anchored_rows.as_ref();
                let (start, end) = if let Some(rows) = rows {
                    let visible = rows.visible(row_offset, inner.height, node.overscan);
                    (visible.start, visible.end)
                } else {
                    (
                        ((row_offset / node.row_height) as usize).saturating_sub(node.overscan),
                        layout::round_up((row_offset + inner.height) / node.row_height)
                            .saturating_add(node.overscan)
                            .min(
                                node.indexed_rows
                                    .map_or(node.children.len(), |rows| rows.count),
                            ),
                    )
                };
                let at = |index| rows.map_or(index as f32 * node.row_height, |rows| rows.at(index));
                let first = node.indexed_rows.map_or(0, |rows| rows.first);
                let range =
                    start.saturating_sub(first)..end.saturating_sub(first).min(node.children.len());
                for local in range {
                    let index = first + local;
                    let child = &node.children[local];
                    self.flash_rows += 1;
                    let row = Rect::new(
                        padded.x,
                        inner.y + at(index) - row_offset,
                        padded.width,
                        at(index + 1) - at(index),
                    );
                    self.paint_node(
                        child,
                        row,
                        content_clip,
                        child_path(path, index),
                        Some(key),
                        canvas,
                    );
                }
            } else {
                let content = match scroll_axis {
                    Axis::Vertical => Rect::new(
                        if self.right_to_left {
                            inner.x + inner.width - width + inline_offset
                        } else {
                            inner.x - inline_offset
                        },
                        inner.y - amount,
                        width,
                        length.max(inner.height),
                    ),
                    Axis::Horizontal if self.right_to_left => Rect::new(
                        inner.x + inner.width - length.max(inner.width) + amount,
                        inner.y,
                        length.max(inner.width),
                        inner.height,
                    ),
                    Axis::Horizontal => Rect::new(
                        inner.x - amount,
                        inner.y,
                        length.max(inner.width),
                        inner.height,
                    ),
                }
                .inset(padding);
                let ancestor = if interactive {
                    inline_key.or(Some(key))
                } else {
                    parent_scroll
                };
                if !self.painting_exit {
                    self.sortable.register_slots(node);
                }
                let flow = self.layout_cache.flow(key, node, content, canvas);
                self.paint_selection(node, path, content, &flow, canvas);
                for (index, (child, bounds)) in
                    node.children.iter().zip(flow.iter().copied()).enumerate()
                {
                    self.paint_node(
                        child,
                        layout_cache::placed(bounds, content, self.right_to_left),
                        content_clip,
                        child_path(path, index),
                        ancestor,
                        canvas,
                    );
                }
            }
            if stretch != 0.0 {
                canvas.pop_scale();
            }
            canvas.pop_clip();
            if let Some(fade) = node.scroll_edge_fade {
                canvas.push_clip(content_clip);
                fade.paint(
                    inner,
                    scroll_axis,
                    self.right_to_left,
                    offset,
                    max_scroll,
                    theme,
                    canvas,
                );
                canvas.pop_clip();
            }
            self.scrollport = outer_scrollport;
            self.animation_scroll = previous_scroll;
            if let Some(scrollbar) = scrollbar.filter(|_| indicator > 0.0) {
                canvas.push_clip(clip.intersection(scrollport));
                scrollbar.paint(theme, indicator, expanded, canvas);
                canvas.pop_clip();
            }
            if radius > 0.0 {
                canvas.pop_clip();
            }
            if let Some((_, _, Some(bar), opacity, expanded)) = inline_scroll
                && opacity > 0.0
            {
                canvas.push_clip(clip.intersection(scrollport));
                bar.paint(theme, opacity, expanded, canvas);
                canvas.pop_clip();
            }
            frame_effects::paint(style, area, radius, true, canvas);
            if let Some(border) = outline {
                paint_outline_width(area, border, radius, border_inset, canvas);
            }
            return;
        }

        let hit_index = self.hits.len();
        if node.kind == NodeKind::TextArea
            && let Some(position) = self.scroll.get(&key)
            && let Some(edit) = self.edits.get_mut(&key)
        {
            edit.y_offset = position.offset;
        }
        if is_edit && node.document.is_some() {
            let edit = self.edits.entry(key).or_insert_with(|| Edit::new(node));
            edit.sync(node);
            let painted = rich_paint::editor(
                node,
                inner,
                edit,
                focused,
                (self.now / 560).is_multiple_of(2),
                canvas,
            );
            edit.x_offset = painted.offset.x;
            edit.y_offset = painted.offset.y;
            edit.scroll_limit = painted.scroll_limit;
            hit.lines = painted.lines;
            hit.images = painted.images;
            self.paint_inline(
                painted.widgets,
                inner.intersection(visible),
                path,
                parent_scroll,
                canvas,
            );
        } else if let crate::Semantic::PinInput { length, masked } = node.semantic {
            let edit = self.edits.entry(key).or_insert_with(|| Edit::new(node));
            edit.sync(node);
            canvas.push_clip(visible);
            hit.lines = pin::paint(node, area, edit, focused, (length, masked), canvas);
            canvas.pop_clip();
        } else if is_edit {
            hit.lines = self.paint_edit(node, inner, key, focused, canvas);
        } else if node.kind == NodeKind::Text
            && let Some(document) = &node.document
        {
            let painted = rich_paint::read_only(node, document, inner, canvas);
            if !self.painting_exit {
                for (bounds, offset, link) in painted.links {
                    if !bounds.intersection(visible).visible() {
                        continue;
                    }
                    let target = child_path(key, offset);
                    self.cursor_regions
                        .push((bounds.intersection(visible), Cursor::Pointer));
                    if self.focus == Some(target) {
                        paint_outline(bounds, ColorRole::Focus.resolve(theme), 2.0, canvas);
                    }
                    self.hits.push(Hit {
                        key: target,
                        action: node.action,
                        area: bounds,
                        clip: visible,
                        kind: NodeKind::Pressable,
                        semantic: crate::Semantic::Link,
                        link: Some(link),
                        gestures: Gesture::TAP,
                        passive_hover: false,
                        focusable: true,
                        ..hit.clone()
                    });
                }
            }
            self.paint_inline(
                painted.widgets,
                inner.intersection(visible),
                path,
                parent_scroll,
                canvas,
            );
        } else if let Some(number) = node.number_motion.as_ref().filter(|_| !self.painting_exit) {
            let value =
                self.lifecycle
                    .scalar(node, path, number.value, number.from, number.options, false);
            canvas.push_clip(visible);
            canvas.text(
                Point::new(inner.x, inner.y),
                &number.format.format(value),
                &style.font,
                style.font_size,
                style.bold,
                style.foreground,
            );
            canvas.pop_clip();
        } else if node.kind == NodeKind::Text {
            canvas.push_clip(visible);
            for (index, line) in self
                .layout_cache
                .lines(key, node, inner.width, canvas)
                .iter()
                .enumerate()
            {
                let x = if self.right_to_left {
                    inner.x + inner.width - line.width
                } else {
                    inner.x
                };
                canvas.text(
                    Point::new(x, inner.y + index as f32 * layout::line_height(node)),
                    &node.text[line.start..line.end],
                    &style.font,
                    style.font_size,
                    style.bold,
                    style.foreground,
                );
            }
            canvas.pop_clip();
        } else if let Some(drawing) = &node.drawing {
            canvas.push_clip(visible);
            drawing.paint(canvas, inner);
            canvas.pop_clip();
        } else if let Some(vector) = &node.vector {
            canvas.push_clip(visible);
            vector.paint(canvas, inner, style.foreground);
            canvas.pop_clip();
        } else if node.kind == NodeKind::Image {
            canvas.push_clip(visible);
            canvas.image(
                inner,
                &node.text,
                style.utility.object_fit.unwrap_or(node.fit),
            );
            canvas.pop_clip();
        } else if node.kind == NodeKind::Icon
            && let Some(glyph) = node.text.chars().next()
        {
            canvas.push_clip(visible);
            canvas.glyph(inner, glyph, &style.font, style.font_size, style.foreground);
            canvas.pop_clip();
        }
        if interactive {
            if node.kind == NodeKind::TextArea {
                self.paint_text_area_scrollbar(node, inner, &mut hit, canvas);
            }
            self.hits.insert(hit_index, hit);
        }
        if !node.children.is_empty() {
            if !self.painting_exit {
                self.sortable.register_slots(node);
            }
            let child_bounds = self.layout_cache.flow(key, node, inner, canvas);
            let joined = node.joined_group();
            // A bottom-aligned toast stack shrinks immediately. Its retained cards
            // can still be moving through the space the stack just released.
            let allow_overflow = |value| {
                node.semantic == crate::Semantic::ToastStack
                    || value == crate::style::Overflow::Visible
            };
            let x = allow_overflow(style.utility.overflow_x);
            let y = allow_overflow(style.utility.overflow_y);
            let child_clip = Rect::new(
                if x { clip.x } else { visible.x },
                if y { clip.y } else { visible.y },
                if x { clip.width } else { visible.width },
                if y { clip.height } else { visible.height },
            );
            canvas.push_clip(child_clip);
            let rounded_clip = radius > 0.0
                && (node.clip_contents
                    || border_inset > 0.0
                    || style.utility.overflow_x.clips()
                    || style.utility.overflow_y.clips());
            if rounded_clip {
                canvas.push_rounded_clip(rounded_content, content_radius);
            }
            self.paint_selection(node, path, inner, &child_bounds, canvas);
            let first_child_hit = self.hits.len();
            let first_child_region = self.input_regions.len();
            for (index, (child, bounds)) in node
                .children
                .iter()
                .zip(child_bounds.iter().copied())
                .enumerate()
            {
                let mut bounds = layout_cache::placed(bounds, inner, self.right_to_left);
                if index == 0
                    && let Some(spacing) = node.sticky
                {
                    let offset = self.sticky_offsets.entry(key).or_default();
                    *offset = spacing.offset(*offset, inner, self.scrollport, bounds.height);
                    bounds.y += *offset;
                }
                let before = self.hits.len();
                let before_regions = self.input_regions.len();
                self.paint_node(
                    child,
                    bounds,
                    child_clip,
                    child_path(path, index),
                    parent_scroll,
                    canvas,
                );
                if node.kind == NodeKind::Stack
                    && index == 1
                    && let Some(spec) = child.reveal
                    && let Some(sheet) = self.hits.get(before).filter(|hit| hit.key == child.key)
                {
                    let header = spec.geometry(Size::new(bounds.width, bounds.height)).header;
                    let exposed = sheet.area.y - bounds.y;
                    let height = if exposed <= header { 0.0 } else { exposed };
                    let cover = Rect::new(bounds.x, bounds.y, bounds.width, height);
                    for region in &mut self.input_regions[first_child_region..before_regions] {
                        region.clip = region.clip.intersection(cover);
                    }
                    for hit in &mut self.hits[first_child_hit..before] {
                        hit.clip = hit.clip.intersection(cover);
                        hit.focusable &= hit.area.intersection(hit.clip).visible();
                    }
                }
            }
            let joined_focus = if joined && !node.inert {
                self.focus.and_then(|key| {
                    self.hits[first_child_hit..].iter().find(|hit| {
                        hit.key == key && hit.focusable && hit.area.intersection(hit.clip).visible()
                    })
                })
            } else {
                None
            };
            if let Some(hit) = joined_focus.filter(|hit| hit.kind == NodeKind::Pressable) {
                let marker = Rect::new(
                    hit.area.x + 5.0,
                    hit.area.y + hit.area.height - 4.0,
                    (hit.area.width - 10.0).max(0.0),
                    2.0,
                );
                canvas.push_clip(hit.clip);
                canvas.fill(marker, ColorRole::Focus.resolve(theme), 1.0);
                canvas.pop_clip();
            }
            if rounded_clip {
                canvas.pop_clip();
            }
            if joined_focus.is_some() {
                outline = Some(ColorRole::Focus.resolve(theme));
            }
            canvas.pop_clip();
        }
        frame_effects::paint(style, area, radius, true, canvas);
        if let Some(border) = outline {
            paint_outline_width(area, border, radius, border_inset.max(1.0), canvas);
        }
    }

    /// The last visible frame and clip for a mounted web surface.
    #[cfg(feature = "webview")]
    pub fn web_view_frame(&self, key: u64) -> Option<(Rect, Rect)> {
        self.web_frames.get(&key).copied()
    }

    fn paint_selection(
        &mut self,
        node: &Node,
        path: u64,
        bounds: Rect,
        flow: &[Rect],
        canvas: &mut dyn Canvas,
    ) {
        if !node.selection_strip() {
            return;
        }
        let target = node.children.iter().zip(flow).find_map(|(child, area)| {
            (area.visible()
                && child
                    .choice
                    .is_some_and(|choice| choice.state == crate::CheckState::Checked))
            .then_some((child.key, *area))
        });
        let area = if self.painting_exit {
            target.map(|(_, area)| area)
        } else {
            self.lifecycle.selection(node, path, target)
        };
        if let Some(area) = area {
            canvas.fill(
                layout_cache::placed(area, bounds, self.right_to_left),
                ColorRole::Selection.resolve(node.style.theme.unwrap_or_default()),
                (node.style.radius - 2.0).max(0.0),
            );
        }
    }

    pub(super) fn paint_inline(
        &mut self,
        widgets: Vec<(Node, Rect, usize)>,
        clip: Rect,
        path: u64,
        parent_scroll: Option<u64>,
        canvas: &mut dyn Canvas,
    ) {
        if widgets.is_empty() {
            return;
        }
        let cached_layout = core::mem::replace(&mut self.layout_cache.enabled, false);
        canvas.push_clip(clip);
        for (mut node, rect, offset) in widgets {
            let scope = child_path(path, offset);
            scope_keys(&mut node, scope);
            self.paint_node(&node, rect, clip, scope, parent_scroll, canvas);
        }
        canvas.pop_clip();
        self.layout_cache.enabled = cached_layout;
    }

    fn paint_list(
        &mut self,
        node: &Node,
        area: Rect,
        clip: Rect,
        key: u64,
        offset: f32,
        canvas: &mut dyn Canvas,
    ) {
        let first = (offset / node.row_height) as usize;
        let last = layout::round_up((offset + area.height) / node.row_height);
        let start = first.saturating_sub(node.overscan);
        let end = last.saturating_add(node.overscan).min(node.count);
        let text = node.style.foreground;
        let background = node.style.list_surface();
        let first_row = background.mix(text, 0.08);
        let second_row = background.mix(text, 0.04);
        let hint = text.mix(background, 0.3);
        for index in start..end {
            self.flash_rows += 1;
            let bounds = Rect::new(
                area.x
                    + if self.right_to_left {
                        8.0_f32.min(area.width)
                    } else {
                        0.0
                    },
                area.y + index as f32 * node.row_height - offset,
                (area.width - 8.0).max(0.0),
                node.row_height,
            );
            #[cfg(debug_assertions)]
            if bounds.intersection(clip).visible() {
                self.drawn += 1;
            }
            let color = if index % 2 == 0 {
                first_row
            } else {
                second_row
            };
            canvas.fill(
                Rect::new(
                    bounds.x,
                    bounds.y + 1.0,
                    bounds.width,
                    (bounds.height - 2.0).max(0.0),
                ),
                color,
                6.0,
            );
            let entry = node.items.get(index);
            let generated;
            let title = if let Some(item) = entry {
                item.title.as_str()
            } else {
                generated = format!("{} {:05}", node.text, index + 1);
                &generated
            };
            let label = entry
                .map(|item| item.subtitle.as_str())
                .unwrap_or("Production sample");
            let mut line = |value: &str, y, size, bold, color| {
                let x = if self.right_to_left {
                    bounds.x + bounds.width - 13.0 - canvas.measure_text(value, "", size, bold)
                } else {
                    bounds.x + 13.0
                };
                canvas.text(Point::new(x, bounds.y + y), value, "", size, bold, color);
            };
            line(title, 5.0, 14.0, true, text);
            if bounds.height >= 42.0 {
                line(label, 25.0, 11.0, false, hint);
            }
            if node.action != 0 && bounds.intersection(clip).visible() {
                let item = entry.map_or(index as u64 + 1, |row| row.key);
                self.hits.push(Hit {
                    key: child_path(key, index),
                    action: node.action,
                    kind: NodeKind::FlashList,
                    semantic: crate::Semantic::Auto,
                    area: bounds,
                    clip,
                    gestures: Gesture::TAP,
                    passive_hover: false,
                    gesture_config: None,
                    gesture_bindings: Vec::new(),
                    pointer_action: 0,
                    text_shortcuts: (0, 0),
                    sort_handle: None,
                    scroll: Some(key),
                    max_scroll: 0.0,
                    scroll_extent: 0.0,
                    scroll_axis: Axis::Vertical,
                    axis_only: false,
                    scrollbar: None,
                    keyboard_scope: None,
                    right_to_left: self.right_to_left,
                    item: Some(item),
                    link: None,
                    focusable: false,
                    auto_grow: false,
                    read_only: false,
                    masked_input: false,
                    #[cfg(all(
                        feature = "desktop",
                        any(target_os = "ios", target_os = "android")
                    ))]
                    input_kind: crate::InputKind::Text,
                    choice: None,
                    file_drop: None,
                    lines: Vec::new(),
                    images: Vec::new(),
                    context_menu: None,
                    window_drag: false,
                    window_control: None,
                    ripple: false,
                    drawing: None,
                });
            }
        }
    }

    fn paint_edit(
        &mut self,
        node: &Node,
        area: Rect,
        key: u64,
        focused: bool,
        canvas: &mut dyn Canvas,
    ) -> Vec<InputLine> {
        let edit = self.edits.entry(key).or_insert_with(|| Edit::new(node));
        edit.sync(node);
        let style = &node.style;
        let masked = node.masked_input();
        const BULLET: char = '•';
        let mut mask = String::new();
        let mut offsets = Vec::new();
        if masked {
            for (offset, _) in edit.text.char_indices() {
                mask.push(BULLET);
                offsets.push(offset);
            }
            offsets.push(edit.text.len());
        }
        let text = if masked { &mask } else { &edit.text };
        let visible_index = |offset: usize| {
            if masked {
                offsets.partition_point(|index| *index < offset) * BULLET.len_utf8()
            } else {
                offset
            }
        };
        let source_index = |index: usize| {
            if masked {
                offsets[index / BULLET.len_utf8()]
            } else {
                index
            }
        };
        let caret = visible_index(edit.caret);
        let lines = layout::lines(text, area.width, node, canvas);
        let height = layout::line_height(node);
        let text_top = if node.kind == NodeKind::Input {
            area.y + (area.height - height * lines.len() as f32).max(0.0) / 2.0
        } else {
            area.y
        };
        let caret_line = lines
            .iter()
            .rposition(|line| line.start <= caret)
            .unwrap_or(0);
        let caret_x = layout::width(node, canvas, &text[lines[caret_line].start..caret]);
        let widest = lines.iter().map(|line| line.width).fold(0.0, f32::max);
        edit.scroll_limit = Point::new(
            if style.wrap {
                0.0
            } else {
                (widest - area.width + 2.0).max(0.0)
            },
            (lines.len() as f32 * height - area.height).max(0.0),
        );
        if focused && edit.follow_caret {
            edit.x_offset = reveal(edit.x_offset, caret_x, (area.width - 2.0).max(1.0));
            edit.y_offset = reveal(
                edit.y_offset,
                caret_line as f32 * height,
                (area.height - height).max(1.0),
            );
        }
        edit.x_offset = edit.x_offset.clamp(0.0, edit.scroll_limit.x);
        edit.y_offset = edit.y_offset.clamp(0.0, edit.scroll_limit.y);
        let theme = style.theme.unwrap_or_default();
        let base_direction = self.right_to_left && !masked;
        let leading = |rtl| {
            if rtl {
                area.x + area.width + edit.x_offset
            } else {
                area.x - edit.x_offset
            }
        };
        let mut marks = Vec::new();
        canvas.push_clip(area);
        if edit.text.is_empty() && !node.placeholder.is_empty() {
            let x = if base_direction {
                leading(true) - layout::width(node, canvas, &node.placeholder)
            } else {
                leading(false)
            };
            canvas.text(
                Point::new(x, text_top),
                &node.placeholder,
                &style.font,
                style.font_size,
                style.bold,
                ColorRole::Muted.resolve(theme),
            );
        }
        let selection = edit.selection();
        let selection = visible_index(selection.start)..visible_index(selection.end);
        for (index, line) in lines.iter().enumerate() {
            let y = text_top + index as f32 * height - edit.y_offset;
            if y + height < area.y || y > area.y + area.height {
                continue;
            }
            let value = &text[line.start..line.end];
            let rtl = paragraph_rtl(text, line.start, base_direction);
            let edge = leading(rtl);
            let position = |offset| if rtl { edge - offset } else { edge + offset };
            let a = selection.start.max(line.start);
            let b = selection.end.min(line.end);
            if focused && a < b {
                let start = layout::width(node, canvas, &text[line.start..a]);
                let end = layout::width(node, canvas, &text[line.start..b]);
                canvas.fill(
                    Rect::new(
                        position(start).min(position(end)),
                        y,
                        (end - start).abs(),
                        height,
                    ),
                    ColorRole::Selection.resolve(theme),
                    2.0,
                );
            }
            canvas.set_text_direction(rtl);
            canvas.text(
                Point::new(if rtl { position(line.width) } else { edge }, y),
                value,
                &style.font,
                style.font_size,
                style.bold,
                style.foreground,
            );
            canvas.set_text_direction(self.right_to_left);
            if focused && index == caret_line && (self.now / 560).is_multiple_of(2) {
                canvas.fill(
                    Rect::new(
                        position(caret_x) - if rtl { 1.5 } else { 0.0 },
                        y + 1.0,
                        1.5,
                        height - 2.0,
                    ),
                    ColorRole::Accent.resolve(theme),
                    0.0,
                );
            }
            let mut positions: Vec<(usize, f32)> = value
                .char_indices()
                .map(|(offset, _)| {
                    (
                        source_index(line.start + offset),
                        position(layout::width(node, canvas, &value[..offset])),
                    )
                })
                .collect();
            positions.push((source_index(line.end), position(line.width)));
            marks.push(InputLine {
                y: y + height / 2.0,
                positions,
            });
        }
        canvas.pop_clip();
        marks
    }

    fn paint_text_area_scrollbar(
        &mut self,
        node: &Node,
        inner: Rect,
        hit: &mut Hit,
        canvas: &mut dyn Canvas,
    ) {
        let edit = &self.edits[&hit.key];
        hit.max_scroll = edit.scroll_limit.y;
        hit.scroll_extent = inner.height;
        hit.scroll_axis = Axis::Vertical;
        let position = self.scroll.entry(hit.key).or_default();
        position.fit(ScrollBounds {
            max: hit.max_scroll,
            extent: inner.height,
        });
        if position.offset != edit.y_offset {
            position.stop();
            position.offset = edit.y_offset;
            if hit.max_scroll > 0.0 {
                position.reveal(self.now);
            }
        }
        let Some(bar) = Scrollbar::new(
            inner,
            Axis::Vertical,
            inner.height + hit.max_scroll,
            if hit.max_scroll > 0.0 {
                position.offset / hit.max_scroll
            } else {
                0.0
            },
            0.0,
            false,
            node.scrollbar,
        ) else {
            return;
        };
        hit.scrollbar = Some(bar);
        let expanded = self.scrollbar_hover == Some(hit.key)
            || self
                .scrollbar_drag
                .as_ref()
                .is_some_and(|drag| drag.key == hit.key);
        let held = self
            .capture
            .as_ref()
            .is_some_and(|capture| capture.scrolling == Some(hit.key));
        let opacity = if bar.always || expanded || held {
            1.0
        } else {
            position.indicator(self.now)
        };
        if opacity > 0.0 {
            canvas.push_clip(inner.intersection(hit.clip));
            bar.paint(
                node.style.theme.unwrap_or_default(),
                opacity,
                expanded,
                canvas,
            );
            canvas.pop_clip();
        }
    }
}
