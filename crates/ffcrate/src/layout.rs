use crate::animation::Disclosures;
use crate::{Align, Axis, Canvas, Distribution, Layout, Node, NodeKind, Rect, Size};
use alloc::{collections::BTreeMap, rc::Rc, vec::Vec};

mod flex;
mod grid;

pub(crate) const UNBOUNDED: f32 = 1_000_000.0;

pub(crate) fn measure(node: &Node, available: Size, canvas: &mut dyn Canvas) -> Size {
    Measure {
        canvas,
        disclosures: None,
        memo: None,
        paragraphs: None,
        sort: None,
    }
    .measure(node, available)
}

type Sample = (Size, Option<Axis>, Size);
pub(crate) type Measurements = BTreeMap<u64, [Option<Sample>; 4]>;

pub(crate) struct Measure<'a> {
    pub(crate) canvas: &'a mut dyn Canvas,
    pub(crate) disclosures: Option<&'a Disclosures>,
    pub(crate) memo: Option<&'a mut Measurements>,
    pub(crate) paragraphs: Option<&'a mut Paragraphs>,
    pub(crate) sort: Option<crate::dnd::Projection>,
}

struct Children<'a> {
    nodes: &'a [Node],
    order: Option<Vec<usize>>,
}

impl<'a> Children<'a> {
    fn get(&self, index: usize) -> &'a Node {
        &self.nodes[self.order.as_ref().map_or(index, |order| order[index])]
    }

    fn iter(&self) -> impl Iterator<Item = &'a Node> + '_ {
        (0..self.nodes.len()).map(|index| self.get(index))
    }
}

impl Measure<'_> {
    fn children<'a>(&self, node: &'a Node) -> Children<'a> {
        Children {
            nodes: &node.children,
            order: self.sort.and_then(|sort| sort.order(&node.children)),
        }
    }

    pub(crate) fn measure(&mut self, node: &Node, available: Size) -> Size {
        self.measure_in(node, available, None)
    }

    fn fraction(&self, node: &Node) -> Option<f32> {
        node.style.collapse.map(|target| {
            self.disclosures
                .and_then(|motion| motion.fraction(node.key))
                .unwrap_or(target)
        })
    }

    fn measure_in(&mut self, node: &Node, available: Size, assigned: Option<Axis>) -> Size {
        if node.measure_key == 0 || self.memo.is_none() {
            return self.natural_size(node, available, assigned);
        }
        // Plain text's intrinsic height depends only on its available width.
        let limits = if node.kind == NodeKind::Text
            && node.document.is_none()
            && assigned != Some(Axis::Vertical)
        {
            Size::new(available.width, UNBOUNDED)
        } else {
            available
        };
        if let Some(size) = self
            .memo
            .as_deref()
            .and_then(|memo| memo.get(&node.measure_key))
            .and_then(|samples| {
                samples.iter().flatten().find_map(|&(size, axis, result)| {
                    (size == limits && axis == assigned).then_some(result)
                })
            })
        {
            return size;
        }
        let size = self.natural_size(node, available, assigned);
        if let Some(memo) = self.memo.as_deref_mut() {
            let samples = memo.entry(node.measure_key).or_default();
            samples.rotate_right(1);
            samples[0] = Some((limits, assigned, size));
        }
        size
    }

    fn natural_size(&mut self, node: &Node, available: Size, assigned: Option<Axis>) -> Size {
        let style = &node.style;
        let insets = style.layout_padding();
        let assigned_width = assigned == Some(Axis::Horizontal);
        let assigned_height = assigned == Some(Axis::Vertical);
        let width = if assigned_width {
            available.width
        } else {
            style.width.unwrap_or(available.width)
        };
        let height = if assigned_height {
            available.height
        } else {
            style.height.unwrap_or(available.height)
        };
        if !assigned_height && let Some(growth) = node.growth() {
            let width = if width >= UNBOUNDED { 240.0 } else { width };
            let row = line_height(node);
            let padding = insets.y();
            let inner = (width - insets.x()).max(0.0);
            let content_height = if let Some(document) = &node.document {
                let layout = crate::text::rich_layout::measure(node, document, inner, self.canvas);
                let rows = layout.lines.len().min(usize::from(growth.max_rows));
                let bottom = layout
                    .lines
                    .get(rows.saturating_sub(1))
                    .map_or(0.0, |line| line.y + line.height);
                bottom + usize::from(growth.min_rows).saturating_sub(rows) as f32 * row
            } else {
                let rows = lines(&node.text, inner, node, self.canvas).len();
                rows.clamp(usize::from(growth.min_rows), usize::from(growth.max_rows)) as f32 * row
            };
            return Size::new(
                width,
                growth
                    .cap(content_height + padding)
                    .max(growth.minimum(row, padding)),
            );
        }
        if (assigned_width || style.width.is_some()) && (assigned_height || style.height.is_some())
        {
            return Size::new(width, height);
        }
        let inner = Size::new(
            (width - insets.x()).max(0.0),
            (height - insets.y()).max(0.0),
        );
        let natural = if let Some(fraction) = self.fraction(node) {
            if fraction == 0.0 {
                Size::default()
            } else {
                let expanded = self.content_size(node, Size::new(inner.width, UNBOUNDED));
                Size::new(expanded.width, expanded.height * fraction)
            }
        } else {
            match node.kind {
                NodeKind::Text if node.document.is_some() => crate::text::rich_layout::measure(
                    node,
                    node.document.as_ref().unwrap(),
                    inner.width,
                    self.canvas,
                )
                .size(),
                NodeKind::Text => {
                    let paragraph_size = |paragraph: &[Line]| {
                        let width = paragraph.iter().map(|line| line.width).fold(0.0, f32::max);
                        Size::new(width, paragraph.len() as f32 * line_height(node))
                    };
                    if style.wrap
                        && node.measure_key != 0
                        && let Some(cache) = self.paragraphs.as_deref_mut()
                    {
                        paragraph_size(&cache.lines(
                            node.measure_key,
                            node,
                            inner.width,
                            self.canvas,
                        ))
                    } else {
                        paragraph_size(&lines(&node.text, inner.width, node, self.canvas))
                    }
                }
                NodeKind::Icon => Size::new(style.font_size, style.font_size),
                NodeKind::Input => Size::new(inner.width.min(180.0), line_height(node)),
                NodeKind::TextArea => Size::new(inner.width.min(240.0), line_height(node) * 3.0),
                NodeKind::Image => Size::new(inner.width.min(240.0), inner.height.min(160.0)),
                NodeKind::ScrollView
                    if node.scroll_auto_height && style.direction.axis() == Axis::Horizontal =>
                {
                    let padding = node.content_padding;
                    let content = self.content_size(
                        node,
                        Size::new(UNBOUNDED, (inner.height - padding.y()).max(0.0)),
                    );
                    Size::new(inner.width, content.height + padding.y())
                }
                NodeKind::ScrollView | NodeKind::FlashList | NodeKind::VirtualRows => {
                    Size::new(inner.width, inner.height.min(220.0))
                }
                NodeKind::Stack => node
                    .children
                    .iter()
                    .fold(Size::default(), |largest, child| {
                        let size = self.measure(child, inner);
                        Size::new(
                            largest.width.max(size.width),
                            largest.height.max(size.height),
                        )
                    }),
                _ => self.content_size(node, inner),
            }
        };
        let minimum = match node.sortable.as_deref() {
            Some(crate::dnd::Role::Group(group)) if group.board != 0 => {
                crate::dnd::BOARD_MIN_HEIGHT
            }
            _ => 0.0,
        };
        Size::new(
            if assigned_width || style.width.is_some() {
                width
            } else {
                let intrinsic = if style.utility.inline_container {
                    0.0
                } else {
                    natural.width
                };
                (intrinsic + insets.x()).min(available.width)
            },
            if assigned_height || style.height.is_some() {
                height
            } else {
                (natural.height + insets.y()).max(minimum)
            },
        )
    }

    pub(crate) fn content_size(&mut self, node: &Node, available: Size) -> Size {
        let children = self.children(node);
        if node.style.layout == Layout::Grid {
            return grid::measure(node, &children, available, self);
        }
        flex::measure(node, &children, available, self)
    }

    pub(crate) fn flow(&mut self, node: &Node, mut area: Rect) -> Vec<Rect> {
        if self.fraction(node).is_some_and(|fraction| fraction < 1.0) {
            area.height = self
                .content_size(node, Size::new(area.width, UNBOUNDED))
                .height;
        }
        if node.kind == NodeKind::Stack {
            return node
                .children
                .iter()
                .map(|child| {
                    Rect::new(
                        area.x,
                        area.y,
                        child.style.width.unwrap_or(area.width).min(area.width),
                        child.style.height.unwrap_or(area.height).min(area.height),
                    )
                })
                .collect();
        }
        let children = self.children(node);
        let placed = if node.style.layout == Layout::Grid {
            grid::flow(node, &children, area, self)
        } else {
            flex::flow(node, &children, area, self)
        };
        // Resolve geometry in visual order and return it by model child index.
        if let Some(order) = children.order {
            let mut indexed = alloc::vec![Rect::default(); placed.len()];
            for (index, rect) in order.into_iter().zip(placed) {
                indexed[index] = rect;
            }
            indexed
        } else {
            placed
        }
    }
}

#[cfg(test)]
fn flow(node: &Node, area: Rect, canvas: &mut dyn Canvas) -> Vec<Rect> {
    Measure {
        canvas,
        disclosures: None,
        memo: None,
        paragraphs: None,
        sort: None,
    }
    .flow(node, area)
}

/// Resolve the leading offset and extra spacing between items.
fn distribute(mode: Distribution, free: f32, count: usize) -> (f32, f32) {
    if count == 0 {
        return (0.0, 0.0);
    }
    match mode {
        Distribution::Center => (free / 2.0, 0.0),
        Distribution::End => (free, 0.0),
        Distribution::CenterSafe if free > 0.0 => (free / 2.0, 0.0),
        Distribution::EndSafe if free > 0.0 => (free, 0.0),
        Distribution::SpaceBetween if count > 1 => (0.0, free.max(0.0) / (count - 1) as f32),
        Distribution::SpaceAround if free > 0.0 => {
            let between = free / count as f32;
            (between / 2.0, between)
        }
        Distribution::SpaceEvenly if free > 0.0 => {
            let between = free / (count + 1) as f32;
            (between, between)
        }
        _ => (0.0, 0.0),
    }
}

fn align_in(alignment: Align, explicit: bool, requested: f32, available: f32) -> (f32, f32) {
    if matches!(alignment, Align::Stretch | Align::Normal) && !explicit {
        return (0.0, available);
    }
    let size = if explicit {
        requested
    } else {
        requested.min(available)
    };
    let free = available - size;
    let offset = match alignment {
        Align::Center => free / 2.0,
        Align::End | Align::BaselineLast => free,
        Align::CenterSafe => free.max(0.0) / 2.0,
        Align::EndSafe => free.max(0.0),
        _ => 0.0,
    };
    (offset, size)
}

fn baseline(node: &Node, height: f32, last: bool) -> f32 {
    if !matches!(
        node.kind,
        NodeKind::Text | NodeKind::Input | NodeKind::TextArea
    ) {
        return height;
    }
    let padding = node.style.layout_padding();
    let size = node.style.font_size;
    let line = line_height(node);
    let ascent = size * 0.8 + (line - size).max(0.0) * 0.5;
    let top = if last {
        (height - padding.bottom - line).max(padding.top)
    } else {
        padding.top
    };
    (top + ascent).min(height)
}

fn axes(axis: Axis, size: Size) -> (f32, f32) {
    match axis {
        Axis::Horizontal => (size.width, size.height),
        Axis::Vertical => (size.height, size.width),
    }
}

fn oriented(axis: Axis, main: f32, cross: f32) -> Size {
    match axis {
        Axis::Horizontal => Size::new(main, cross),
        Axis::Vertical => Size::new(cross, main),
    }
}

pub(crate) fn line_height(node: &Node) -> f32 {
    node.line_height
        .unwrap_or_else(|| text_row_height(node.style.font_size))
}

pub(crate) fn text_row_height(font_size: f32) -> f32 {
    round_up(font_size * 1.32) as f32
}

pub(crate) fn round_up(value: f32) -> usize {
    let floor = value as usize;
    floor.saturating_add(usize::from(value > floor as f32))
}

#[derive(Clone)]
pub(crate) struct Line {
    pub start: usize,
    pub end: usize,
    pub width: f32,
}

type ParagraphSample = (f32, Rc<[Line]>);

#[derive(Default)]
pub(crate) struct Paragraphs(BTreeMap<u64, [Option<ParagraphSample>; 2]>);

impl Paragraphs {
    pub(crate) fn lines(
        &mut self,
        key: u64,
        node: &Node,
        width: f32,
        canvas: &mut dyn Canvas,
    ) -> Rc<[Line]> {
        let entries = self.0.entry(key).or_default();
        if let Some(paragraph) = entries
            .iter()
            .flatten()
            .find_map(|(limit, paragraph)| (*limit == width).then(|| paragraph.clone()))
        {
            return paragraph;
        }
        let paragraph: Rc<[Line]> = lines(&node.text, width, node, canvas).into();
        entries.rotate_right(1);
        entries[0] = Some((width, paragraph.clone()));
        paragraph
    }
}

pub(crate) fn width(node: &Node, canvas: &mut dyn Canvas, text: &str) -> f32 {
    canvas.measure_text(
        text,
        &node.style.font,
        node.style.font_size,
        node.style.bold,
    )
}

pub(crate) fn lines(text: &str, max_width: f32, node: &Node, canvas: &mut dyn Canvas) -> Vec<Line> {
    let mut result = Vec::new();
    let mut paragraph_start = 0;
    for paragraph in text.split('\n') {
        let full_width = width(node, canvas, paragraph);
        let mut start = 0;
        let mut measured = full_width;
        if node.style.wrap && max_width > 0.0 && full_width > max_width {
            let mut push = |start, end, width| {
                result.push(Line {
                    start: paragraph_start + start,
                    end: paragraph_start + end,
                    width,
                });
            };
            let mut measure = |text: &str| width(node, canvas, text);
            if node.kind == NodeKind::Text {
                (start, measured) =
                    wrap_label(paragraph, full_width, max_width, &mut measure, &mut push);
            } else {
                start = wrap_chars(
                    paragraph,
                    0,
                    paragraph.len(),
                    0,
                    max_width,
                    &mut measure,
                    &mut push,
                );
                if start > 0 {
                    measured = measure(&paragraph[start..]);
                }
            }
        }
        result.push(Line {
            start: paragraph_start + start,
            end: paragraph_start + paragraph.len(),
            width: measured,
        });
        paragraph_start += paragraph.len() + 1;
    }
    result
}

fn wrap_label(
    paragraph: &str,
    full_width: f32,
    max_width: f32,
    measure: &mut impl FnMut(&str) -> f32,
    push: &mut impl FnMut(usize, usize, f32),
) -> (usize, f32) {
    let mut start = 0;
    let mut span_start = 0;
    let mut measured = 0.0;
    for span in paragraph.split_inclusive(char::is_whitespace) {
        let end = span_start + span.len();
        // Shape complete candidates so that kerning and script context are kept.
        let combined = if start == 0 && end == paragraph.len() {
            full_width
        } else {
            measure(&paragraph[start..end])
        };
        if combined <= max_width {
            measured = combined;
        } else {
            let alone = (start != span_start).then(|| measure(span));
            if let Some(width) = alone.filter(|width| *width <= max_width) {
                push(start, span_start, measured);
                start = span_start;
                measured = width;
            } else {
                start = wrap_chars(paragraph, span_start, end, start, max_width, measure, push);
                measured = measure(&paragraph[start..end]);
            }
        }
        span_start = end;
    }
    (start, measured)
}

fn wrap_chars(
    paragraph: &str,
    span_start: usize,
    span_end: usize,
    mut start: usize,
    max_width: f32,
    measure: &mut impl FnMut(&str) -> f32,
    push: &mut impl FnMut(usize, usize, f32),
) -> usize {
    let mut break_at = (span_start > start).then_some(span_start);
    for (relative, ch) in paragraph[span_start..span_end].char_indices() {
        let index = span_start + relative;
        let next = index + ch.len_utf8();
        if index > start && measure(&paragraph[start..next]) > max_width {
            let end = break_at.filter(|at| *at > start).unwrap_or(index);
            push(start, end, measure(&paragraph[start..end]));
            start = end;
            break_at = None;
        }
        if ch.is_whitespace() {
            break_at = Some(next);
        }
    }
    start
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Basis, Color, Direction, FlexWrap, ImageFit, Point, Track};

    #[derive(Default)]
    struct Geometry {
        measurements: usize,
    }

    impl Canvas for Geometry {
        fn fill(&mut self, _: Rect, _: Color, _: f32) {}
        fn text(&mut self, _: Point, _: &str, _: &str, _: f32, _: bool, _: Color) {}
        fn measure_text(&mut self, text: &str, _: &str, _: f32, _: bool) -> f32 {
            self.measurements += 1;
            let width: f32 = text
                .chars()
                .map(|ch| match ch {
                    ' ' => 3.0,
                    '🔔' => 25.0,
                    _ => 7.0,
                })
                .sum();
            width - 2.0 * text.matches("AV").count() as f32
        }
        fn image(&mut self, _: Rect, _: &str, _: ImageFit) {}
        fn push_clip(&mut self, _: Rect) {}
        fn pop_clip(&mut self) {}
    }

    fn line_bounds(lines: Vec<Line>) -> Vec<(usize, usize, f32)> {
        lines
            .into_iter()
            .map(|line| (line.start, line.end, line.width))
            .collect()
    }

    #[test]
    fn wrapped_labels_shape_fewer_candidates_than_the_editor() {
        let text = "AV Уроки с преподавателем помогают выстроить уверенный ритм обучения. ";
        let text = text.repeat(8);
        let mut canvas = Geometry::default();
        let actual = lines(&text, 320.0, &Node::label().wrap(true), &mut canvas);
        let label_measurements = canvas.measurements;
        canvas.measurements = 0;
        let expected = lines(&text, 320.0, &Node::text_area().wrap(true), &mut canvas);
        assert_eq!(line_bounds(actual), line_bounds(expected));
        assert!(
            label_measurements * 3 < canvas.measurements,
            "wrapped label measured {label_measurements} substrings, editor measured {}",
            canvas.measurements,
        );
    }

    #[test]
    fn wrapped_labels_keep_explicit_breaks_and_hard_word_boundaries() {
        let text = "  AV AV\t\tраз-два\n\n🔔 AV漢字かな語語\u{2003}http://localhost/path\n  \n";
        let mut canvas = Geometry::default();
        for width in [1.0, 3.0, 7.0, 13.0, 14.0, 16.0, 25.0, 80.0] {
            let actual = lines(text, width, &Node::label().wrap(true), &mut canvas);
            let expected = lines(text, width, &Node::text_area().wrap(true), &mut canvas);
            assert_eq!(line_bounds(actual), line_bounds(expected), "width {width}");
        }
    }

    #[test]
    fn flex_wrap_uses_main_and_cross_gaps_and_respects_item_alignment() {
        let view = Node::view()
            .direction(Direction::Row)
            .flex_wrap(FlexWrap::Wrap)
            .justify_content(Distribution::SpaceBetween)
            .align_content(Distribution::Start)
            .row_gap(8.0)
            .column_gap(12.0)
            .children([
                Node::view().width(70.0).height(20.0),
                Node::view().width(70.0).height(10.0).align_self(Align::End),
                Node::view().width(70.0).height(20.0),
            ]);
        assert_eq!(
            flow(
                &view,
                Rect::new(0.0, 0.0, 160.0, 80.0),
                &mut Geometry::default()
            ),
            [
                Rect::new(0.0, 0.0, 70.0, 20.0),
                Rect::new(90.0, 10.0, 70.0, 10.0),
                Rect::new(0.0, 28.0, 70.0, 20.0)
            ],
        );
    }

    #[test]
    fn shrink_distributes_by_basis_weight_and_reverse_keeps_source_indices() {
        let item = || Node::view().flex_basis(Basis::Pixels(100.0)).height(20.0);
        let view = Node::view()
            .direction(Direction::RowReverse)
            .children([item().flex_shrink(2.0), item().flex_shrink(1.0)]);
        let cells = flow(
            &view,
            Rect::new(0.0, 0.0, 140.0, 20.0),
            &mut Geometry::default(),
        );
        assert!((cells[0].x - 80.0).abs() < 0.01 && (cells[0].width - 60.0).abs() < 0.01);
        assert!(cells[1].x.abs() < 0.01 && (cells[1].width - 80.0).abs() < 0.01);
    }

    #[test]
    fn grid_uses_explicit_tracks_on_both_axes() {
        let view = Node::view()
            .display(Layout::Grid)
            .column_gap(10.0)
            .row_gap(5.0)
            .columns([Track::Pixels(40.0), Track::Fr(1.0)])
            .rows([Track::Pixels(20.0), Track::Fr(1.0)])
            .children([Node::view(), Node::view(), Node::view()]);
        assert_eq!(
            flow(
                &view,
                Rect::new(0.0, 0.0, 110.0, 100.0),
                &mut Geometry::default()
            ),
            [
                Rect::new(0.0, 0.0, 40.0, 20.0),
                Rect::new(50.0, 0.0, 60.0, 20.0),
                Rect::new(0.0, 25.0, 40.0, 75.0)
            ],
        );
    }
}
