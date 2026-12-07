use alloc::{vec, vec::Vec};

use crate::{
    Action, ActionKind, Canvas, Color, ContextMenu, Key, MenuItem, MenuPreview, MenuStyle, Point,
    Rect, Size, Theme,
};

const MARGIN: f32 = 6.0;
const PAD: f32 = 5.0;
const OPEN_DELAY_MS: u64 = 145;
const SWITCH_DELAY_MS: u64 = 210;
const TRANSIT_DELAY_MS: u64 = 680;
const DEPTH_LIMIT: usize = 12;
const ENTER_MS: u64 = 180;
const EXIT_MS: u64 = 140;

pub(super) struct State {
    target: u64,
    at: Point,
    style: MenuStyle,
    panels: Vec<Panel>,
    aim: Option<Point>,
    pending: Option<Hover>,
    pressed: Option<(usize, usize)>,
    preview: Option<Preview>,
    theme: Theme,
    opened: u64,
    closing: Option<(u64, f32)>,
    reduced: bool,
}

struct Preview {
    options: MenuPreview,
    area: Rect,
    content: Size,
    offset: Point,
    drag: Option<Point>,
    reactions: Vec<Rect>,
    pressed: Option<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct Hold {
    pub pointer: u32,
    pub start: Point,
    pub due: u64,
}

struct Hover {
    position: Point,
    target: Option<(usize, usize)>,
    deadline: u64,
    protected: bool,
}

struct Panel {
    items: Vec<MenuItem>,
    area: Rect,
    rows: Vec<Rect>,
    active: Option<usize>,
    scroll: f32,
    max_scroll: f32,
    opens_left: bool,
}

impl Panel {
    fn new(items: Vec<MenuItem>) -> Self {
        Self {
            items,
            area: Rect::default(),
            rows: Vec::new(),
            active: None,
            scroll: 0.0,
            max_scroll: 0.0,
            opens_left: false,
        }
    }

    fn hit(&self, point: Point) -> Option<usize> {
        if !self.area.contains(point) {
            return None;
        }
        self.rows.iter().position(|row| row.contains(point))
    }

    fn selectable(&self, row: usize) -> bool {
        self.items
            .get(row)
            .is_some_and(|item| item.enabled && (item.action != 0 || !item.children.is_empty()))
    }
}

impl State {
    pub(super) fn new(
        target: u64,
        at: Point,
        menu: ContextMenu,
        theme: Theme,
        now: u64,
        reduced: bool,
    ) -> Self {
        let mut style = menu.style.unwrap_or_else(|| MenuStyle::for_theme(theme));
        if !style.font_size.is_finite() {
            style.font_size = 14.0;
        }
        if !style.row_height.is_finite() {
            style.row_height = 32.0;
        }
        Self {
            target,
            at,
            style,
            panels: vec![Panel::new(menu.items)],
            aim: None,
            pending: None,
            pressed: None,
            theme,
            opened: now,
            closing: None,
            reduced,
            preview: menu.preview.map(|options| Preview {
                options,
                area: Rect::default(),
                content: Size::default(),
                offset: Point::default(),
                drag: None,
                reactions: Vec::new(),
                pressed: None,
            }),
        }
    }

    pub(super) fn previews(&self, key: u64) -> bool {
        self.target == key && self.preview.is_some()
    }

    pub(super) fn has_preview(&self) -> bool {
        self.preview.is_some()
    }

    pub(super) fn closing(&self) -> bool {
        self.closing.is_some()
    }

    pub(super) fn close(&mut self, now: u64) -> bool {
        if self.closing() {
            return true;
        }
        let opacity = self.opacity(now);
        if self.reduced || opacity == 0.0 {
            return false;
        }
        self.closing = Some((now, opacity));
        self.pending = None;
        true
    }

    pub(super) fn closed(&self, now: u64) -> bool {
        self.closing
            .is_some_and(|(start, _)| now.saturating_sub(start) >= EXIT_MS)
    }

    pub(super) fn animating(&self, now: u64) -> bool {
        self.closing() || !self.reduced && now.saturating_sub(self.opened) <= ENTER_MS
    }

    pub(super) fn opacity(&self, now: u64) -> f32 {
        if self.reduced {
            return 1.0;
        }
        if let Some((start, intensity)) = self.closing {
            let elapsed = now.saturating_sub(start).min(EXIT_MS) as f32 / EXIT_MS as f32;
            return intensity * (1.0 - crate::Easing::EaseInOut.sample(elapsed));
        }
        let elapsed = now.saturating_sub(self.opened).min(ENTER_MS) as f32 / ENTER_MS as f32;
        crate::Easing::EaseOut.sample(elapsed)
    }

    fn backdrop_radius(&self) -> f32 {
        self.preview
            .as_ref()
            .map_or(0.0, |preview| preview.options.blur)
    }

    #[cfg(all(
        feature = "desktop",
        any(target_os = "macos", target_os = "ios", target_os = "android")
    ))]
    pub(super) fn uses_backdrop(&self) -> bool {
        self.backdrop_radius() > 0.0
    }

    pub(super) fn paint_backdrop(&self, viewport: Rect, now: u64, canvas: &mut dyn Canvas) {
        let blur = self.backdrop_radius();
        if blur == 0.0 {
            return;
        }
        let amount = self.opacity(now);
        let mut tint = match self.theme {
            Theme::Light => Color::rgba(248, 250, 253, 146),
            Theme::Dark => Color::rgba(12, 16, 24, 155),
        };
        tint.a = (f32::from(tint.a) * amount) as u8;
        let radius = blur * amount;
        if radius > 0.3 {
            canvas.backdrop_blur(viewport, radius, 0.0, tint);
        } else if tint.a != 0 {
            canvas.fill(viewport, tint, 0.0);
        }
    }

    pub(super) fn preview_frame(
        &mut self,
        anchor: Rect,
        viewport: Rect,
        canvas: &mut dyn Canvas,
    ) -> (Rect, Rect) {
        let Some(preview) = &mut self.preview else {
            return (anchor, anchor);
        };
        let reaction_height = if preview.options.reactions.is_empty() {
            0.0
        } else {
            50.0
        };
        let menu_height = if self.panels[0].items.is_empty() {
            0.0
        } else {
            (self.style.row_height * self.panels[0].items.len() as f32 + 2.0 * PAD)
                .min(viewport.height * 0.42)
                .max(24.0)
                + PAD
        };
        let width = anchor.width.min((viewport.width - 2.0 * MARGIN).max(1.0));
        let height = anchor
            .height
            .min((viewport.height - reaction_height - menu_height - 2.0 * MARGIN).max(1.0));
        let x = anchor.x.clamp(
            viewport.x + MARGIN,
            (viewport.x + viewport.width - width - MARGIN).max(viewport.x + MARGIN),
        );
        let y = anchor.y.clamp(
            viewport.y + MARGIN + reaction_height,
            (viewport.y + viewport.height - height - menu_height - MARGIN)
                .max(viewport.y + MARGIN + reaction_height),
        );
        preview.area = Rect::new(x, y, width, height);
        preview.content = Size::new(anchor.width, anchor.height);
        preview.scroll(0.0, 0.0);
        self.at = Point::new(x, y + height + PAD);
        canvas.fill(preview.area, self.style.background, self.style.radius);
        let area = Rect::new(
            x - preview.offset.x,
            y - preview.offset.y,
            anchor.width,
            anchor.height,
        );
        (area, preview.area)
    }

    pub(super) fn paint(&mut self, viewport: Size, canvas: &mut dyn Canvas) {
        let available_w = (viewport.width - 2.0 * MARGIN).max(1.0);
        let available_h = (viewport.height - 2.0 * MARGIN).max(1.0);
        let style = &self.style;
        let font = style.font_size.clamp(9.0, 36.0);
        let item_height = style.row_height.clamp(font + 9.0, 78.0);
        let mut parent: Option<Rect> = None;
        if let Some(preview) = &mut self.preview {
            preview.paint_reactions(viewport, style, canvas);
        }
        for (level, panel) in self.panels.iter_mut().enumerate() {
            if panel.items.is_empty() {
                continue;
            }
            let w = panel
                .items
                .iter()
                .map(|item| canvas.measure_text(&item.label, &style.font, font, false) + 44.0)
                .fold(style.min_width.max(60.0), f32::max)
                .min(available_w);
            let row_height = |item: &MenuItem| if item.separator { 9.0 } else { item_height };
            let content_h = panel.items.iter().map(row_height).sum::<f32>() + 2.0 * PAD;
            let maximum = if level == 0 && self.preview.is_some() {
                (viewport.height - self.at.y - MARGIN).max(1.0)
            } else {
                available_h
            };
            let h = content_h.min(maximum);
            let pos = if let Some(row) = parent {
                let left = row.x - MARGIN;
                let right = viewport.width - row.x - row.width - MARGIN;
                panel.opens_left = right < w && left > right;
                Point::new(
                    if panel.opens_left {
                        row.x - w - 1.0
                    } else {
                        row.x + row.width + 1.0
                    },
                    row.y - PAD,
                )
            } else {
                Point::new(
                    self.at.x,
                    if self.at.y + h <= viewport.height {
                        self.at.y
                    } else {
                        self.at.y - h
                    },
                )
            };
            let x = pos
                .x
                .clamp(MARGIN, (viewport.width - w - MARGIN).max(MARGIN));
            let y = pos
                .y
                .clamp(MARGIN, (viewport.height - h - MARGIN).max(MARGIN));
            panel.max_scroll = (content_h - h).max(0.0);
            panel.scroll = panel.scroll.clamp(0.0, panel.max_scroll);
            panel.area = Rect::new(x, y, w, h);
            canvas.fill(panel.area, style.border, style.radius);
            canvas.fill(
                panel.area.inset(crate::Edges::all(1.0)),
                style.background,
                (style.radius - 1.0).max(0.0),
            );
            let viewport = panel.area.inset(crate::Edges::all(PAD));
            canvas.push_clip(viewport);
            panel.rows.clear();
            let mut next_y = y + PAD - panel.scroll;
            for (index, item) in panel.items.iter().enumerate() {
                let row = Rect::new(x + PAD, next_y, (w - PAD * 2.0).max(0.0), row_height(item));
                next_y += row.height;
                panel.rows.push(row.intersection(viewport));
                if !row.intersection(viewport).visible() {
                    continue;
                }
                if item.separator {
                    canvas.fill(
                        Rect::new(row.x + 8.0, row.y + 4.0, (row.width - 16.0).max(0.0), 1.0),
                        style.border,
                        0.0,
                    );
                } else {
                    if Some(index) == panel.active {
                        canvas.fill(row, style.highlight, 5.0);
                    }
                    let top = row.y + (item_height - font * 1.32) / 2.0;
                    let color = if item.enabled {
                        style.foreground
                    } else {
                        style.disabled
                    };
                    canvas.text(
                        Point::new(row.x + 9.0, top),
                        &item.label,
                        &style.font,
                        font,
                        false,
                        color,
                    );
                    if !item.children.is_empty() {
                        let size = 12.0;
                        crate::BuiltinIcon::ChevronRight.paint(
                            canvas,
                            Rect::new(
                                row.x + row.width - 21.0,
                                row.y + (row.height - size) / 2.0,
                                size,
                                size,
                            ),
                            color,
                        );
                    }
                }
            }
            canvas.pop_clip();
            parent = panel
                .active
                .and_then(|index| panel.rows.get(index).copied());
        }
    }

    fn hit(&self, point: Point) -> Option<(usize, usize)> {
        self.panels
            .iter()
            .enumerate()
            .rev()
            .find_map(|(level, panel)| panel.hit(point).map(|row| (level, row)))
    }

    fn highlight(&mut self, level: usize, row: usize) {
        if self.panels[level].active == Some(row)
            && (self.panels.len() > level + 1 || self.panels[level].items[row].children.is_empty())
        {
            return;
        }
        self.panels.truncate(level + 1);
        let can_open = self.panels.len() < DEPTH_LIMIT;
        let panel = &mut self.panels[level];
        if panel.selectable(row) {
            panel.active = Some(row);
            let item = &panel.items[row];
            if !item.children.is_empty() && can_open {
                let child = Panel::new(item.children.clone());
                self.panels.push(child);
            }
        } else {
            panel.active = None;
        }
    }

    pub(super) fn moved(&mut self, at: Point, now: u64) -> bool {
        if let Some(preview) = &mut self.preview
            && let Some(previous) = preview.drag
        {
            preview.drag = Some(at);
            return preview.scroll(previous.x - at.x, previous.y - at.y);
        }
        let hit = self.hit(at);
        if let Some(level) = self.panels.len().checked_sub(2) {
            let parent = &self.panels[level];
            if hit.is_some_and(|(depth, row)| depth == level && parent.active == Some(row)) {
                self.aim = Some(at);
                self.pending = None;
                return false;
            }
            if hit.is_none_or(|(depth, _)| depth <= level) {
                let recent = self.pending.as_ref().filter(|hover| hover.protected);
                let protection = self.aim.and_then(|origin| {
                    travel_progress(
                        origin,
                        recent.map(|hover| hover.position),
                        at,
                        &self.panels[level + 1],
                    )
                });
                if let Some(progress) = protection {
                    let deadline = recent
                        .filter(|_| progress <= 0.5)
                        .map_or(now + TRANSIT_DELAY_MS, |hover| hover.deadline);
                    self.pending = Some(Hover {
                        position: at,
                        target: hit,
                        deadline,
                        protected: true,
                    });
                } else {
                    self.defer(hit, at, now + SWITCH_DELAY_MS);
                }
                return false;
            }
        }
        if let Some((level, row)) = hit
            && self.panels[level].selectable(row)
            && !self.panels[level].items[row].children.is_empty()
            && level + 1 == self.panels.len()
        {
            let changed = self.panels[level].active != Some(row);
            self.panels[level].active = Some(row);
            self.defer(hit, at, now + OPEN_DELAY_MS);
            return changed;
        }
        self.pending = None;
        self.aim = None;
        self.follow(hit, at)
    }

    fn defer(&mut self, target: Option<(usize, usize)>, position: Point, deadline: u64) {
        let deadline = self
            .pending
            .as_ref()
            .filter(|hover| !hover.protected && hover.target == target)
            .map_or(deadline, |hover| hover.deadline);
        self.pending = Some(Hover {
            position,
            target,
            deadline,
            protected: false,
        });
    }

    fn follow(&mut self, hit: Option<(usize, usize)>, at: Point) -> bool {
        let before = self.panels.len();
        let Some((level, row)) = hit else {
            if !self.inside(at) && before > 1 {
                self.panels.truncate(1);
                self.panels[0].active = None;
                return true;
            }
            return false;
        };
        let changed = self.panels[level].active != Some(row);
        self.highlight(level, row);
        if self.panels.len() > level + 1 {
            self.aim = Some(at);
        }
        changed || self.panels.len() != before
    }

    pub(super) fn tick(&mut self, now: u64) -> bool {
        let Some(at) = self
            .pending
            .as_ref()
            .filter(|hover| hover.deadline <= now)
            .map(|hover| hover.position)
        else {
            return false;
        };
        self.pending = None;
        self.aim = None;
        self.follow(self.hit(at), at)
    }

    pub(super) fn inside(&self, at: Point) -> bool {
        self.panels.iter().any(|panel| panel.area.contains(at))
            || self.preview.as_ref().is_some_and(|preview| {
                preview.area.contains(at) || preview.reaction_at(at).is_some()
            })
    }

    pub(super) fn down(&mut self, at: Point) -> bool {
        self.pending = None;
        if let Some(preview) = &mut self.preview {
            preview.pressed = preview.reaction_at(at);
            preview.drag = preview.area.contains(at).then_some(at);
        }
        self.pressed = self.hit(at);
        self.inside(at)
    }

    pub(super) fn up(&mut self, at: Point) -> Option<Action> {
        if let Some(preview) = &mut self.preview {
            preview.drag = None;
            if let Some(pressed) = preview.pressed.take() {
                let reaction = preview.options.reactions.get(pressed)?;
                if preview.reaction_at(at) == Some(pressed) {
                    let mut action =
                        Action::new(self.target, reaction.action, ActionKind::MenuSelect);
                    action.position = at;
                    action.value.clone_from(&reaction.emoji);
                    return Some(action);
                }
            }
        }
        let pressed = self.pressed.take()?;
        (self.hit(at) == Some(pressed))
            .then(|| self.activate(pressed, at))
            .flatten()
    }

    fn activate(&mut self, (level, row): (usize, usize), at: Point) -> Option<Action> {
        let item = self.panels[level].items.get(row)?;
        if !item.enabled {
            return None;
        }
        if !item.children.is_empty() {
            self.highlight(level, row);
            self.aim = Some(at);
            return None;
        }
        let mut action = Action::new(self.target, item.action, ActionKind::MenuSelect);
        action.position = at;
        (item.action != 0).then_some(action)
    }

    pub(super) fn key(&mut self, key: Key) -> Option<Action> {
        self.pending = None;
        self.aim = None;
        let mut level = self.panels.len() - 1;
        match key {
            Key::Left if level > 0 => {
                self.panels.pop();
                self.aim = None;
            }
            Key::Up | Key::Down => {
                let panel = &mut self.panels[level];
                let count = panel.items.len();
                if count == 0 {
                    return None;
                }
                let start = panel
                    .active
                    .unwrap_or(if key == Key::Up { 0 } else { count - 1 });
                panel.active = (1..=count)
                    .map(|i| {
                        (start
                            + if key == Key::Up {
                                count - (i % count)
                            } else {
                                i
                            })
                            % count
                    })
                    .find(|index| panel.selectable(*index));
                if let Some(row) = panel.active.and_then(|index| panel.rows.get(index))
                    && !row.visible()
                {
                    let height = self
                        .style
                        .row_height
                        .clamp(self.style.font_size.clamp(9.0, 36.0) + 9.0, 78.0);
                    let end = panel
                        .items
                        .iter()
                        .take(panel.active.unwrap() + 1)
                        .map(|item| if item.separator { 9.0 } else { height })
                        .sum::<f32>();
                    panel.scroll =
                        (end - (panel.area.height - 2.0 * PAD)).clamp(0.0, panel.max_scroll);
                }
            }
            Key::Right | Key::Enter | Key::Space => {
                if self.panels[level].active.is_none() && level > 0 {
                    level -= 1;
                }
                let row = self.panels[level].active?;
                if !self.panels[level].items[row].children.is_empty()
                    && self.panels.len() == level + 1
                    && self.panels.len() < DEPTH_LIMIT
                {
                    self.panels
                        .push(Panel::new(self.panels[level].items[row].children.clone()));
                } else if key != Key::Right {
                    return self.activate((level, row), self.at);
                }
            }
            _ => {}
        }
        None
    }

    pub(super) fn wheel(&mut self, at: Point, dy: f32) -> bool {
        let Some(level) = self
            .panels
            .iter()
            .rposition(|panel| panel.area.contains(at))
        else {
            return false;
        };
        let panel = &mut self.panels[level];
        let next = (panel.scroll + dy).clamp(0.0, panel.max_scroll);
        if next == panel.scroll {
            return false;
        }
        panel.scroll = next;
        panel.active = None;
        self.panels.truncate(level + 1);
        self.aim = None;
        self.pending = None;
        true
    }

    pub(super) fn preview_wheel(&mut self, at: Point, dx: f32, dy: f32) -> bool {
        self.preview
            .as_mut()
            .is_some_and(|preview| preview.area.contains(at) && preview.scroll(dx, dy))
    }
}

impl Preview {
    fn scroll(&mut self, dx: f32, dy: f32) -> bool {
        let next = Point::new(
            (self.offset.x + dx).clamp(0.0, (self.content.width - self.area.width).max(0.0)),
            (self.offset.y + dy).clamp(0.0, (self.content.height - self.area.height).max(0.0)),
        );
        let previous = core::mem::replace(&mut self.offset, next);
        previous != next
    }

    fn reaction_at(&self, point: Point) -> Option<usize> {
        self.reactions.iter().position(|rect| rect.contains(point))
    }

    fn paint_reactions(&mut self, viewport: Size, style: &MenuStyle, canvas: &mut dyn Canvas) {
        self.reactions.clear();
        let count = self.options.reactions.len();
        if count == 0 {
            return;
        }
        let width = ((viewport.width - 2.0 * MARGIN).max(1.0) / count as f32).min(39.0);
        let size = width * count as f32;
        let x = self
            .area
            .x
            .min((viewport.width - size - MARGIN).max(MARGIN));
        let y = self.area.y - 45.0;
        canvas.fill(Rect::new(x, y, size, 40.0), style.background, 18.0);
        for (index, reaction) in self.options.reactions.iter().enumerate() {
            let rect = Rect::new(x + index as f32 * width, y, width, 40.0);
            let font = (width * 0.67).min(23.0);
            let ink = canvas.measure_text(&reaction.emoji, "", font, false);
            canvas.text(
                Point::new(
                    rect.x + (rect.width - ink) / 2.0,
                    y + (40.0 - font * 1.32) / 2.0,
                ),
                &reaction.emoji,
                "",
                font,
                false,
                style.foreground,
            );
            self.reactions.push(rect);
        }
    }
}

fn travel_progress(
    origin: Point,
    previous: Option<Point>,
    at: Point,
    submenu: &Panel,
) -> Option<f32> {
    let edge = if submenu.opens_left {
        submenu.area.x + submenu.area.width
    } else {
        submenu.area.x
    };
    let run = edge - origin.x;
    let progress = previous.map_or(0.0, |last| (at.x - last.x) * run.signum());
    if run.abs() < 1.0 || progress < -9.0 {
        return None;
    }
    let progress = (at.x - origin.x) / run;
    if !(-0.025..=1.08).contains(&progress) {
        return None;
    }
    let low = origin.y + (submenu.area.y - 12.0 - origin.y) * progress - 9.0;
    let high = origin.y + (submenu.area.y + submenu.area.height + 12.0 - origin.y) * progress + 9.0;
    (at.y >= low && at.y <= high)
        .then(|| previous.map_or(1.0, |last| (at.x - last.x) * run.signum()))
}
