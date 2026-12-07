#![no_std]
//! Order changes for a drag-and-drop collection. It can be used with any renderer.

extern crate alloc;

use alloc::vec::Vec;
use core::fmt;

pub const DRAG_DISTANCE: f32 = 6.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Move the source into the target's index, shifting the intervening items.
    #[default]
    Move,
    /// Exchange the source and target, preserving every other index.
    Swap,
}

impl Mode {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Move => "move",
            Self::Swap => "swap",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReorderError {
    Missing(u64),
    Duplicate(u64),
}

impl fmt::Display for ReorderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(id) => write!(f, "missing sortable item {id}"),
            Self::Duplicate(id) => write!(f, "duplicate sortable item {id}"),
        }
    }
}

impl core::error::Error for ReorderError {}

/// An order change expressed in stable item IDs. The target identifies the final index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reorder {
    pub source: u64,
    pub target: u64,
    pub mode: Mode,
}

impl Reorder {
    pub const fn new(source: u64, target: u64, mode: Mode) -> Self {
        Self {
            source,
            target,
            mode,
        }
    }

    /// Apply against the current order without cloning or reallocating any items.
    /// If either ID is absent or ambiguous, the order is left intact.
    pub fn apply<T>(self, items: &mut [T], key: impl Fn(&T) -> u64) -> Result<bool, ReorderError> {
        let mut source = None;
        let mut target = None;
        for (index, item) in items.iter().enumerate() {
            let id = key(item);
            if id == self.source && source.replace(index).is_some() {
                return Err(ReorderError::Duplicate(id));
            }
            if id == self.target && target.replace(index).is_some() {
                return Err(ReorderError::Duplicate(id));
            }
        }
        let source = source.ok_or(ReorderError::Missing(self.source))?;
        let target = target.ok_or(ReorderError::Missing(self.target))?;
        if source == target {
            return Ok(false);
        }
        match self.mode {
            Mode::Swap => items.swap(source, target),
            Mode::Move if source < target => items[source..=target].rotate_left(1),
            Mode::Move => items[target..=source].rotate_right(1),
        }
        Ok(true)
    }
}

/// Move one item between two lists on a board. A missing anchor means append.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub source: u64,
    pub item: u64,
    pub destination: u64,
    pub before: Option<u64>,
}

impl Transfer {
    pub const fn new(source: u64, item: u64, destination: u64, before: Option<u64>) -> Self {
        Self {
            source,
            item,
            destination,
            before,
        }
    }

    /// Validate both lists before removing the item from the source.
    pub fn apply<T>(
        self,
        source: &mut Vec<T>,
        destination: &mut Vec<T>,
        key: impl Fn(&T) -> u64,
    ) -> Result<(), ReorderError> {
        let find = |items: &[T], id| {
            let mut matches = items.iter().enumerate().filter(|(_, item)| key(item) == id);
            let index = matches.next().ok_or(ReorderError::Missing(id))?.0;
            if matches.next().is_some() {
                return Err(ReorderError::Duplicate(id));
            }
            Ok(index)
        };
        let from = find(source, self.item)?;
        if destination.iter().any(|item| key(item) == self.item) {
            return Err(ReorderError::Duplicate(self.item));
        }
        let to = match self.before {
            Some(anchor) => find(destination, anchor)?,
            None => destination.len(),
        };
        destination.insert(to, source.remove(from));
        Ok(())
    }
}

/// Scroll speed in logical pixels per second, based on proximity to the viewport edge.
pub fn edge_velocity(position: f32, start: f32, end: f32) -> f32 {
    const EDGE: f32 = 44.0;
    const SPEED: f32 = 620.0;
    let edge = EDGE.min((end - start) / 2.0);
    if edge <= 0.0 || position < start || position > end {
        return 0.0;
    }
    let leading = ((start + edge - position) / edge).clamp(0.0, 1.0);
    let trailing = ((position - (end - edge)) / edge).clamp(0.0, 1.0);
    SPEED * (trailing * trailing - leading * leading)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_validates_both_lists_and_inserts_into_an_empty_column() {
        let mut source = alloc::vec![1, 2];
        let mut empty = Vec::new();
        let stale = Transfer::new(10, 2, 20, Some(9));
        assert_eq!(
            stale.apply(&mut source, &mut empty, |id| *id),
            Err(ReorderError::Missing(9))
        );
        assert_eq!(source, [1, 2]);
        assert!(empty.is_empty());
        let change = Transfer::new(10, 2, 20, None);
        assert_eq!(change.apply(&mut source, &mut empty, |id| *id), Ok(()));
        assert_eq!(source, [1]);
        assert_eq!(empty, [2]);
        assert_eq!(
            Transfer::new(10, 1, 20, Some(2)).apply(&mut source, &mut empty, |id| *id),
            Ok(())
        );
        assert_eq!(empty, [1, 2]);
    }

    #[test]
    fn swap_and_move_produce_different_orders_in_both_directions() {
        for (mode, forward, backward) in [
            (Mode::Swap, [4, 2, 3, 1, 5], [1, 5, 3, 4, 2]),
            (Mode::Move, [2, 3, 4, 1, 5], [1, 5, 2, 3, 4]),
        ] {
            let mut items = [1, 2, 3, 4, 5];
            assert_eq!(
                Reorder::new(1, 4, mode).apply(&mut items, |id| *id),
                Ok(true)
            );
            assert_eq!(items, forward);
            let mut items = [1, 2, 3, 4, 5];
            assert_eq!(
                Reorder::new(5, 2, mode).apply(&mut items, |id| *id),
                Ok(true)
            );
            assert_eq!(items, backward);
        }
    }

    #[test]
    fn an_invalid_or_same_item_drop_never_mutates_the_order() {
        let mut items = [1, 2, 2, 3];
        for (change, result) in [
            (Reorder::new(3, 1, Mode::Move), Ok(true)),
            (
                Reorder::new(3, 2, Mode::Move),
                Err(ReorderError::Duplicate(2)),
            ),
            (
                Reorder::new(3, 4, Mode::Swap),
                Err(ReorderError::Missing(4)),
            ),
            (Reorder::new(3, 3, Mode::Move), Ok(false)),
        ] {
            let before = items;
            assert_eq!(change.apply(&mut items, |id| *id), result);
            if result != Ok(true) {
                assert_eq!(items, before);
            }
        }
    }

    #[test]
    fn edge_scrolling_has_a_dead_zone_and_stays_inside_the_viewport() {
        assert!(edge_velocity(3.0, 0.0, 100.0) < 0.0);
        assert_eq!(edge_velocity(50.0, 0.0, 100.0), 0.0);
        assert!(edge_velocity(97.0, 0.0, 100.0) > 0.0);
        assert_eq!(edge_velocity(110.0, 0.0, 100.0), 0.0);
    }
}
