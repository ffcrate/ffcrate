//! Geometry and pagination for a virtual timeline or chat feed.
use alloc::{
    collections::{BTreeMap, BTreeSet},
    vec::Vec,
};
use core::ops::Range;

use crate::{Action, ActionKind, Node, Point};

#[cfg(not(target_has_atomic = "ptr"))]
use alloc::rc::Rc as Shared;
#[cfg(target_has_atomic = "ptr")]
use alloc::sync::Arc as Shared;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edge {
    Start,
    End,
}

pub struct FeedRow {
    pub key: u64,
    pub height: f32,
    pub content: Node,
}

impl FeedRow {
    pub fn new(key: u64, height: f32, content: impl Into<Node>) -> Self {
        Self {
            key,
            height,
            content: content.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FeedError {
    Key,
    Height,
    Extent,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RowMetrics {
    pub(crate) keys: Vec<u64>,
    pub(crate) offsets: Vec<f32>,
    pub(crate) report: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rows(pub(crate) Shared<RowMetrics>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct IndexedRows {
    pub(crate) first: usize,
    pub(crate) count: usize,
    pub(crate) report: u64,
    pub(crate) initial: f32,
    pub(crate) copy: u64,
    pub(crate) select_all: u64,
}

impl Rows {
    fn build(rows: &[FeedRow]) -> Result<Self, FeedError> {
        let mut keys = BTreeSet::new();
        let mut ordered = Vec::with_capacity(rows.len());
        let mut offsets = Vec::with_capacity(rows.len() + 1);
        offsets.push(0.0);
        let mut extent = 0.0;
        for row in rows {
            if row.key == 0 || !keys.insert(row.key) {
                return Err(FeedError::Key);
            }
            if !row.height.is_finite() || !(1.0..=100_000.0).contains(&row.height) {
                return Err(FeedError::Height);
            }
            extent += row.height;
            if extent > 8_000_000.0 {
                return Err(FeedError::Extent);
            }
            offsets.push(extent);
            ordered.push(row.key);
        }
        Ok(Self(Shared::new(RowMetrics {
            keys: ordered,
            offsets,
            report: 0,
        })))
    }

    pub(crate) fn same_layout(&self, other: &Self) -> bool {
        Shared::ptr_eq(&self.0, &other.0)
            || (self.0.keys == other.0.keys && self.0.offsets == other.0.offsets)
    }

    pub(crate) fn at(&self, index: usize) -> f32 {
        self.0.offsets[index]
    }
    pub(crate) fn key(&self, index: usize) -> u64 {
        self.0.keys[index]
    }
    pub(crate) fn length(&self) -> f32 {
        *self.0.offsets.last().unwrap_or(&0.0)
    }

    pub(crate) fn visible(&self, top: f32, height: f32, overscan: usize) -> Range<usize> {
        let count = self.0.keys.len();
        let first = self
            .0
            .offsets
            .partition_point(|value| *value <= top)
            .saturating_sub(1);
        let last = self
            .0
            .offsets
            .partition_point(|value| *value < top + height);
        first.saturating_sub(overscan).min(count)..last.saturating_add(overscan).min(count)
    }

    pub(crate) fn rebase(
        &self,
        previous: &Self,
        offset: f32,
        leading: f32,
        old_leading: f32,
    ) -> f32 {
        if previous.0.keys.is_empty() || self.0.keys.is_empty() {
            return offset;
        }
        if self.same_layout(previous) && leading == old_leading {
            return offset;
        }
        let top = offset - old_leading;
        let old_index = previous
            .0
            .offsets
            .partition_point(|value| *value <= top)
            .saturating_sub(1)
            .min(previous.0.keys.len() - 1);
        let next_indices: BTreeMap<_, _> = self
            .0
            .keys
            .iter()
            .enumerate()
            .map(|(index, key)| (*key, index))
            .collect();
        let candidates = (old_index..previous.0.keys.len()).chain((0..old_index).rev());
        for index in candidates {
            if let Some(&next) = next_indices.get(&previous.key(index)) {
                let relative = top - previous.at(index);
                let limit = self.at(next + 1) - self.at(next);
                return (self.at(next) + relative.min(limit) + leading).max(0.0);
            }
        }
        offset
    }
}

impl Node {
    /// Render a window of fixed-height rows with a scrollbar for the entire source.
    /// The scene supplies rows around the offset reported by `on_feed_viewport`.
    pub fn indexed_feed(
        key: u64,
        count: usize,
        first: usize,
        height: f32,
        rows: impl IntoIterator<Item = Node>,
    ) -> Result<Self, FeedError> {
        if key == 0 {
            return Err(FeedError::Key);
        }
        if !height.is_finite() || !(1.0..=100_000.0).contains(&height) {
            return Err(FeedError::Height);
        }
        let rows: Vec<_> = rows.into_iter().collect();
        if count as f32 * height > 80_000_000.0 || first > count || rows.len() > count - first {
            return Err(FeedError::Extent);
        }
        let mut node = Self::virtual_rows().key(key).row_height(height);
        node.children = rows;
        node.indexed_rows = Some(IndexedRows {
            first,
            count,
            report: 0,
            initial: 0.0,
            copy: 0,
            select_all: 0,
        });
        Ok(node)
    }

    /// Initial vertical offset for a newly mounted indexed feed.
    pub fn initial_feed_offset(mut self, offset: f32) -> Self {
        if let Some(rows) = &mut self.indexed_rows
            && offset.is_finite()
        {
            rows.initial = offset.max(0.0);
        }
        self
    }

    /// Route native Copy and Select All to the source that owns the text.
    pub fn feed_selection_actions(mut self, copy: u64, select_all: u64) -> Self {
        if let Some(rows) = &mut self.indexed_rows {
            rows.copy = copy;
            rows.select_all = select_all;
        }
        self
    }

    /// Build a variable-height virtual list. Stable row keys keep the visible anchor
    /// fixed when a page is prepended or heights above it change.
    pub fn anchored_feed(
        key: u64,
        rows: impl IntoIterator<Item = FeedRow>,
    ) -> Result<Self, FeedError> {
        if key == 0 {
            return Err(FeedError::Key);
        }
        let rows: Vec<_> = rows.into_iter().collect();
        let metrics = Rows::build(&rows)?;
        let mut node = Self::virtual_rows().key(key);
        node.children = rows
            .into_iter()
            .map(|row| row.content.key(row.key).height(row.height))
            .collect();
        node.anchored_rows = Some(metrics);
        Ok(node)
    }

    pub fn on_feed_viewport(mut self, action: u64) -> Self {
        if let Some(rows) = &mut self.anchored_rows {
            Shared::make_mut(&mut rows.0).report = action;
        }
        if let Some(rows) = &mut self.indexed_rows {
            rows.report = action;
        }
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeedViewport {
    pub offset: f32,
    pub extent: f32,
    pub height: f32,
}

impl FeedViewport {
    pub fn from_action(action: &Action) -> Option<Self> {
        (action.kind == ActionKind::ScrollViewport).then_some(Self {
            offset: action.position.y,
            extent: action.delta.y,
            height: action.scale,
        })
    }

    pub(crate) fn action(self, target: u64, handler: u64) -> Action {
        let mut action = Action::new(target, handler, ActionKind::ScrollViewport);
        action.position = Point::new(0.0, self.offset);
        action.delta = Point::new(0.0, self.extent);
        action.scale = self.height;
        action
    }
}

/// De-duplicates page requests at both edges until the caller supplies the result.
/// Call `update` when the viewport changes, then `complete` with the server cursor.
#[derive(Clone, Debug)]
pub struct Pagination<T> {
    start: PageEdge<T>,
    end: PageEdge<T>,
    threshold: f32,
}

#[derive(Clone, Debug)]
struct PageEdge<T> {
    cursor: Option<T>,
    pending: bool,
}

impl<T: Clone> Pagination<T> {
    pub fn new(start: Option<T>, end: Option<T>, threshold: f32) -> Self {
        Self {
            start: PageEdge {
                cursor: start,
                pending: false,
            },
            end: PageEdge {
                cursor: end,
                pending: false,
            },
            threshold: if threshold.is_finite() {
                threshold.max(0.0)
            } else {
                0.0
            },
        }
    }

    pub fn update(&mut self, offset: f32, extent: f32, viewport: f32) -> Vec<(Edge, T)> {
        let mut result = Vec::new();
        for (edge, state, distance) in [
            (Edge::Start, &mut self.start, offset),
            (Edge::End, &mut self.end, extent - (offset + viewport)),
        ] {
            if distance <= self.threshold
                && !state.pending
                && let Some(cursor) = &state.cursor
            {
                state.pending = true;
                result.push((edge, cursor.clone()));
            }
        }
        result
    }

    pub fn complete(&mut self, edge: Edge, next: Option<T>) {
        let state = self.edge(edge);
        *state = PageEdge {
            cursor: next,
            pending: false,
        };
    }

    pub fn retry(&mut self, edge: Edge) {
        self.edge(edge).pending = false;
    }

    fn edge(&mut self, edge: Edge) -> &mut PageEdge<T> {
        match edge {
            Edge::Start => &mut self.start,
            Edge::End => &mut self.end,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn prepend_and_remeasure_keep_the_row_and_its_relative_offset() {
        let metrics = |rows: &[(u64, f32)]| {
            Rows::build(
                &rows
                    .iter()
                    .map(|(key, height)| FeedRow::new(*key, *height, Node::view()))
                    .collect::<Vec<_>>(),
            )
            .unwrap()
        };
        let base = metrics(&[(1, 25.0), (2, 60.0), (3, 10.0)]);
        let next = metrics(&[(4, 33.0), (1, 35.0), (2, 60.0), (3, 10.0)]);
        assert_eq!(next.rebase(&base, 37.0, 0.0, 0.0), 80.0);
        assert_eq!(next.visible(80.0, 27.0, 0), 2..3);
        let mut pages = Pagination::new(Some(10), Some(20), 30.0);
        assert_eq!(
            pages.update(10.0, 100.0, 70.0),
            vec![(Edge::Start, 10), (Edge::End, 20)]
        );
        assert!(pages.update(10.0, 100.0, 70.0).is_empty());
        pages.complete(Edge::Start, None);
        pages.retry(Edge::End);
        assert_eq!(pages.update(10.0, 100.0, 70.0), vec![(Edge::End, 20)]);
    }
}
