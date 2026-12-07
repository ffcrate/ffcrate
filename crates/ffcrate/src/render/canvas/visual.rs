use crate::{
    Affine, Animate, Canvas, Color, FontTraits, ImageCrop, ImageFit, Inline, Node, Point, Property,
    Rect, Theme, When,
    animation::{Animations, Channel},
};
use alloc::{collections::BTreeMap, vec::Vec};

use super::{child_path, edit::Edit, screen_path};

#[derive(Default)]
pub(super) struct Visuals {
    pub(super) animations: Animations,
    pub(super) hover_areas: BTreeMap<u64, HoverArea>,
    pub(super) hover_buttons: Vec<usize>,
}

pub(super) struct HoverArea {
    pub(super) bounds: Rect,
    pub(super) order: usize,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Preparation {
    pub(super) needs_tree: bool,
    pub(super) input_rules: bool,
    pub(super) viewport_rules: bool,
    pub(super) container_rules: bool,
    pub(super) pointer_surfaces: bool,
    pub(super) layout_changes: bool,
    pub(super) disclosures: bool,
    pub(super) layout_transitions: bool,
    pub(super) foreground: crate::widgets::layers::LayerScope,
}

impl Preparation {
    pub(super) fn for_node(node: &Node) -> Self {
        let mut result = Self::default();
        result.include(node, crate::widgets::layers::LayerScope::default());
        result
    }

    fn include(&mut self, node: &Node, inherited_scope: crate::widgets::layers::LayerScope) {
        let scope = if let Some(layer) = node.layer {
            let scope = inherited_scope.enter(layer, node.key);
            self.foreground.consider(layer, scope);
            scope
        } else {
            inherited_scope
        };
        self.disclosures |= node.style.collapse.is_some();
        self.pointer_surfaces |= node.pointer_surface.is_some();
        self.layout_transitions |= has_layout_transition(node);
        let live_conditions = When::HOVER.and(When::FOCUS).and(When::PRESSED).0;
        self.needs_tree |= node.growth().is_some()
            || !node.style.transitions.is_empty()
            || node.motion.is_some()
            || node
                .vector
                .as_ref()
                .is_some_and(|vector| vector.timing.is_some())
            || node.layer.is_some()
            || node.style.theme.is_some()
            || !node.style.rules.is_empty();
        for rule in &node.style.rules {
            self.viewport_rules |= rule.query.viewport();
            self.container_rules |= rule.query.container();
            self.layout_changes |= rule.query.viewport() || rule.query.container();
            if rule.when.0 & live_conditions != 0 {
                self.input_rules = true;
                self.layout_changes |= !matches!(
                    rule.property,
                    Property::Background
                        | Property::Foreground
                        | Property::Border
                        | Property::Radius
                        | Property::Opacity
                        | Property::Ripple
                        | Property::Cursor
                );
            }
        }
        for child in &node.children {
            self.include(child, scope);
        }
        if let Some(document) = &node.document {
            for item in document.items() {
                if let Inline::Widget { node, .. } = item {
                    self.include(node, scope);
                }
            }
        }
    }
}

fn has_layout_transition(node: &Node) -> bool {
    node.style
        .transitions
        .iter()
        .any(|transition| matches!(transition.property, Animate::Width | Animate::Height))
}

pub(crate) fn key(node: &Node, path: u64) -> u64 {
    if node.key == 0 {
        path | (1 << 63)
    } else {
        node.key
    }
}

#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub(super) now: u64,
    pub(super) width: f32,
    pub(super) memoize_layout: bool,
    pub(super) pointer: Option<Point>,
    pub(super) hover_floor: usize,
    pub(super) hover_scope: Option<u64>,
    pub(super) focused: Option<u64>,
    pub(super) pressed: Option<u64>,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct StyleInputs {
    width: u32,
    focused: Option<u64>,
    pressed: Option<u64>,
    pub(super) hovered: Vec<u64>,
    hover_scope: Option<u64>,
}

impl Visuals {
    pub(super) fn advance_layout(
        &mut self,
        tree: &mut crate::widgets::layers::LayerTree,
        now: u64,
    ) {
        self.animations.layout_active = false;
        self.resample_layout(&mut tree.body, 1, now);
        for entry in &mut tree.entries {
            self.resample_layout(&mut entry.node, 1, now);
        }
        self.animations.active = self.animations.layout_active;
    }

    fn resample_layout(&mut self, node: &mut Node, path: u64, now: u64) {
        if node.measure_key != 0 {
            return;
        }
        let path = node.global.map_or(path, crate::GlobalId::path);
        let path = node.navigation.as_ref().map_or(path, screen_path);
        if has_layout_transition(node) {
            let key = key(node, path);
            self.animations.resample_layout(&mut node.style, key, now);
        }
        for (index, child) in node.children.iter_mut().enumerate() {
            self.resample_layout(child, child_path(path, index), now);
        }
        if let Some(document) = &mut node.document {
            for (index, inline) in document.items.iter_mut().enumerate() {
                if let Inline::Widget { node, .. } = inline {
                    self.resample_layout(node, child_path(path, index), now);
                }
            }
        }
    }

    pub(super) fn inputs(&self, frame: Frame) -> StyleInputs {
        StyleInputs {
            width: frame.width.to_bits(),
            focused: frame.focused,
            pressed: frame.pressed,
            hovered: self.hovered(frame.pointer, frame.hover_floor).collect(),
            hover_scope: frame.hover_scope,
        }
    }

    pub(super) fn hovered(
        &self,
        point: Option<Point>,
        min_order: usize,
    ) -> impl Iterator<Item = u64> + '_ {
        point.into_iter().flat_map(move |point| {
            self.hover_areas.iter().filter_map(move |(&key, area)| {
                (area.order >= min_order && area.bounds.contains(point)).then_some(key)
            })
        })
    }

    pub(super) fn prepare(
        &mut self,
        node: &mut Node,
        layers: &mut [crate::widgets::layers::Entry],
        frame: Frame,
        retained: bool,
        edits: &BTreeMap<u64, Edit>,
        query_area: Option<(Rect, &mut dyn Canvas)>,
    ) {
        self.animations.begin();
        let in_scope = |scope| Frame {
            pointer: frame.pointer.filter(|_| frame.hover_scope == Some(scope)),
            ..frame
        };
        let mut widths = BTreeMap::new();
        if let Some((area, canvas)) = query_area {
            // Inline-size containment makes the parent width independent of its own
            // queried children. Each pass makes one more level of nested containers
            // available to descendants before animation and painting begin.
            let passes = container_depth(node).max(
                layers
                    .iter()
                    .map(|layer| container_depth(&layer.node))
                    .max()
                    .unwrap_or(0),
            );
            for _ in 0..passes {
                let mut next = BTreeMap::new();
                let mut draft = node.clone();
                let context = Resolve {
                    widths: &widths,
                    animate: false,
                    edits,
                };
                self.resolve(
                    &mut draft,
                    Theme::Dark,
                    1,
                    in_scope(0),
                    &context,
                    None,
                    false,
                );
                collect_widths(&draft, area, 1, canvas, &mut next);
                for layer in layers.iter() {
                    let mut draft = layer.node.clone();
                    self.resolve(
                        &mut draft,
                        Theme::Dark,
                        1,
                        in_scope(layer.scope.hover),
                        &context,
                        None,
                        false,
                    );
                    let size = crate::layout::measure(
                        &draft,
                        crate::Size::new(area.width, area.height),
                        canvas,
                    );
                    collect_widths(
                        &draft,
                        Rect::new(0.0, 0.0, size.width, size.height),
                        1,
                        canvas,
                        &mut next,
                    );
                }
                if next == widths {
                    break;
                }
                widths = next;
            }
        }
        let context = Resolve {
            widths: &widths,
            animate: true,
            edits,
        };
        self.resolve(node, Theme::Dark, 1, in_scope(0), &context, None, false);
        for layer in layers {
            let mut layer_frame = in_scope(layer.scope.hover);
            layer_frame.memoize_layout |= retained && layer.node.global.is_some();
            self.resolve(
                &mut layer.node,
                Theme::Dark,
                1,
                layer_frame,
                &context,
                None,
                false,
            );
        }
        self.hover_areas.clear();
    }

    fn resolve(
        &mut self,
        node: &mut Node,
        theme: Theme,
        path: u64,
        frame: Frame,
        context: &Resolve<'_>,
        container: Option<f32>,
        rtl: bool,
    ) {
        #[cfg(feature = "i18n")]
        let rtl = node.reading_direction.map_or(rtl, |direction| {
            direction == crate::i18n::TextDirection::Rtl
        });
        let frame = Frame {
            pointer: frame.pointer.filter(|_| !node.inert),
            ..frame
        };
        let path = node.global.map_or(path, crate::GlobalId::path);
        let path = node.navigation.as_ref().map_or(path, screen_path);
        let theme = node.style.theme.unwrap_or(theme);
        let key = key(node, path);
        if node.growth().is_some()
            && let Some(edit) = context.edits.get(&key)
        {
            edit.measure_content(node);
        }
        let mut state = match theme {
            Theme::Dark => When::DARK,
            Theme::Light => When::LIGHT,
        };
        if !node.enabled {
            state = state.and(When::DISABLED);
        }
        if node.enabled
            && frame.pointer.is_some_and(|point| {
                self.hover_areas.get(&key).is_some_and(|area| {
                    area.order >= frame.hover_floor && area.bounds.contains(point)
                })
            })
        {
            state = state.and(When::HOVER);
        }
        if frame.focused == Some(key) {
            state = state.and(When::FOCUS);
        }
        if frame.pressed == Some(key) {
            state = state.and(When::PRESSED);
        }
        node.style
            .resolve(theme, state, frame.width, container, rtl);
        let container = if node.style.utility.inline_container {
            context.widths.get(&key).copied()
        } else {
            container
        };
        if context.animate {
            self.animations.apply(&mut node.style, key, frame.now);
            if let Some(motion) = &mut node.motion {
                let position = self.animations.phase(
                    key,
                    Channel::Component,
                    motion.signature(),
                    motion.timing,
                    frame.now,
                );
                motion.presentation = motion.sample(position).pose;
            }
            if let Some(vector) = &mut node.vector
                && let Some(timing) = vector.timing
            {
                let position = self.animations.phase(
                    key,
                    Channel::Stroke,
                    vector.signature(timing),
                    timing,
                    frame.now,
                );
                vector.progress = timing.easing.sample(position);
            }
        }
        for (index, child) in node.children.iter_mut().enumerate() {
            self.resolve(
                child,
                theme,
                child_path(path, index),
                frame,
                context,
                container,
                rtl,
            );
        }
        let mut animated_geometry = frame.memoize_layout
            && (node.style.collapse.is_some()
                || has_layout_transition(node)
                || node.children.iter().any(|child| child.measure_key == 0));
        if let Some(document) = &mut node.document {
            for (index, inline) in document.items.iter_mut().enumerate() {
                if let Inline::Widget { node, .. } = inline {
                    self.resolve(
                        node,
                        theme,
                        child_path(path, index),
                        frame,
                        context,
                        container,
                        rtl,
                    );
                    animated_geometry |= node.measure_key == 0;
                }
            }
        }
        node.measure_key = if frame.memoize_layout && !animated_geometry {
            key
        } else {
            0
        };
    }
}

struct Resolve<'a> {
    widths: &'a BTreeMap<u64, f32>,
    edits: &'a BTreeMap<u64, Edit>,
    animate: bool,
}

fn container_depth(node: &Node) -> usize {
    let own = node
        .style
        .rules
        .iter()
        .any(|rule| rule.property == Property::Container);
    let nested = node.children.iter().map(container_depth).max().unwrap_or(0);
    usize::from(own) + nested
}

fn collect_widths(
    node: &Node,
    area: Rect,
    path: u64,
    canvas: &mut dyn Canvas,
    widths: &mut BTreeMap<u64, f32>,
) {
    let path = node.global.map_or(path, crate::GlobalId::path);
    let path = node.navigation.as_ref().map_or(path, screen_path);
    let mut inner = area.inset(node.style.layout_padding());
    if node.style.utility.inline_container {
        widths.insert(key(node, path), inner.width.max(0.0));
    }
    if node.children.is_empty() {
        return;
    }
    let mut layout = crate::layout::Measure {
        canvas,
        disclosures: None,
        memo: None,
        paragraphs: None,
        sort: None,
    };
    if node.kind == crate::NodeKind::ScrollView
        || node.style.utility.overflow_y.scrolls()
        || node.style.utility.overflow_x.scrolls()
    {
        let horizontal = node.style.utility.overflow_x.scrolls()
            && !node.style.utility.overflow_y.scrolls()
            || node.style.direction.axis() == crate::Axis::Horizontal;
        inner = inner.inset(node.content_padding);
        if horizontal {
            inner.width = layout
                .content_size(
                    node,
                    crate::Size::new(crate::layout::UNBOUNDED, inner.height),
                )
                .width
                .max(inner.width);
        } else {
            inner.height = layout
                .content_size(
                    node,
                    crate::Size::new(inner.width, crate::layout::UNBOUNDED),
                )
                .height
                .max(inner.height);
        }
    }
    for (index, (child, bounds)) in node
        .children
        .iter()
        .zip(layout.flow(node, inner))
        .enumerate()
    {
        collect_widths(child, bounds, child_path(path, index), canvas, widths);
    }
}

pub(super) struct Fade<'a> {
    pub(super) canvas: &'a mut dyn Canvas,
    pub(super) opacity: f32,
}

impl Fade<'_> {
    fn paint_color(&self, mut color: Color) -> Color {
        color.a = (f32::from(color.a) * self.opacity) as u8;
        color
    }
}

impl Canvas for Fade<'_> {
    fn linear_gradient(&mut self, area: Rect, radius: f32, mut gradient: crate::GradientPaint<'_>) {
        gradient.opacity *= self.opacity;
        self.canvas.linear_gradient(area, radius, gradient);
    }
    fn shade(
        &mut self,
        area: Rect,
        radius: f32,
        material: crate::shader::Material,
        instance: u64,
        seconds: f32,
        opacity: f32,
    ) -> crate::shader::DrawStatus {
        self.canvas.shade(
            area,
            radius,
            material,
            instance,
            seconds,
            opacity * self.opacity,
        )
    }
    fn set_text_direction(&mut self, right_to_left: bool) {
        self.canvas.set_text_direction(right_to_left);
    }

    fn fill(&mut self, rect: Rect, color: Color, radius: f32) {
        self.canvas.fill(rect, self.paint_color(color), radius);
    }

    fn text(&mut self, at: Point, text: &str, font: &str, size: f32, bold: bool, color: Color) {
        self.canvas
            .text(at, text, font, size, bold, self.paint_color(color));
    }

    fn measure_text(&mut self, text: &str, font: &str, size: f32, bold: bool) -> f32 {
        self.canvas.measure_text(text, font, size, bold)
    }

    fn styled_text(
        &mut self,
        at: Point,
        text: &str,
        font: &str,
        size: f32,
        traits: FontTraits,
        color: Color,
    ) {
        self.canvas
            .styled_text(at, text, font, size, traits, self.paint_color(color));
    }

    fn measure_styled_text(
        &mut self,
        text: &str,
        font: &str,
        size: f32,
        traits: FontTraits,
    ) -> f32 {
        self.canvas.measure_styled_text(text, font, size, traits)
    }

    fn glyph(&mut self, rect: Rect, glyph: char, font: &str, size: f32, color: Color) {
        self.canvas
            .glyph(rect, glyph, font, size, self.paint_color(color));
    }

    fn image_size(&mut self, path: &str) -> Option<crate::Size> {
        self.canvas.image_size(path)
    }

    fn image(&mut self, rect: Rect, path: &str, fit: ImageFit) {
        self.cropped_image(rect, path, fit, ImageCrop::FULL);
    }

    fn cropped_image(&mut self, rect: Rect, path: &str, fit: ImageFit, crop: ImageCrop) {
        self.image_opacity(rect, path, fit, crop, 1.0);
    }

    fn image_opacity(
        &mut self,
        rect: Rect,
        path: &str,
        fit: ImageFit,
        crop: ImageCrop,
        opacity: f32,
    ) {
        self.canvas
            .image_opacity(rect, path, fit, crop, self.opacity * opacity);
    }

    fn backdrop_blur(&mut self, rect: Rect, radius: f32, corners: f32, tint: Color) {
        self.canvas
            .backdrop_blur(rect, radius * self.opacity, corners, self.paint_color(tint));
    }

    fn backdrop_blur_fade(&mut self, rect: Rect, radius: f32, corners: f32) {
        self.canvas
            .backdrop_blur_fade(rect, radius * self.opacity, corners);
    }

    fn push_clip(&mut self, rect: Rect) {
        self.canvas.push_clip(rect);
    }
    fn push_rounded_clip(&mut self, rect: Rect, radius: f32) {
        self.canvas.push_rounded_clip(rect, radius);
    }
    fn push_transform(&mut self, transform: Affine) -> bool {
        self.canvas.push_transform(transform)
    }
    fn pop_transform(&mut self) {
        self.canvas.pop_transform();
    }
    fn push_scale(&mut self, anchor: Point, x: f32, y: f32) {
        self.canvas.push_scale(anchor, x, y);
    }
    fn pop_scale(&mut self) {
        self.canvas.pop_scale();
    }
    fn ellipse(&mut self, rect: Rect, color: Color) {
        self.canvas.ellipse(rect, self.paint_color(color));
    }
    fn stroke_path(&mut self, points: &[Point], width: f32, color: Color) {
        self.canvas
            .stroke_path(points, width, self.paint_color(color));
    }
    fn fill_polygon(&mut self, points: &[Point], color: Color) {
        self.canvas.fill_polygon(points, self.paint_color(color));
    }
    fn pop_clip(&mut self) {
        self.canvas.pop_clip();
    }
}
