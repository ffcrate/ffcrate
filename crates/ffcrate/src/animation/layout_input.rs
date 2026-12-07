use core::hash::{Hash, Hasher};

use crate::{Basis, Node, Property, Track};

struct Digest(u64);

impl Hasher for Digest {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    }

    fn write_usize(&mut self, value: usize) {
        self.write(&(value as u64).to_le_bytes());
    }

    fn write_isize(&mut self, value: isize) {
        self.write(&(value as i64).to_le_bytes());
    }
}

impl Digest {
    fn flow(&mut self, node: &Node) {
        let style = &node.style;
        for value in [
            style.row_gap(),
            style.column_gap(),
            style.padding.top,
            style.padding.right,
            style.padding.bottom,
            style.padding.left,
        ] {
            self.write_u32(value.to_bits());
        }
        for value in [
            style.layout as u8,
            style.direction as u8,
            style.flex_wrap as u8,
            style.justify as u8,
            style.align as u8,
            style.align_content as u8,
            style.justify_items as u8,
            style.grid_columns,
            style.grid_rows,
        ] {
            self.write_u8(value);
        }
        for tracks in [&node.tracks, &node.row_tracks] {
            self.write_usize(tracks.len());
            for track in tracks {
                let (kind, size) = match *track {
                    Track::Pixels(size) => (0, size),
                    Track::Fr(size) => (1, size),
                };
                self.write_u8(kind);
                self.write_u32(size.to_bits());
            }
        }
        #[cfg(feature = "i18n")]
        self.write_u8(
            node.reading_direction
                .map_or(0, |direction| direction as u8 + 1),
        );
    }

    fn footprint(&mut self, node: &Node) {
        let style = &node.style;
        self.write_u8(node.kind as u8);
        node.key.hash(self);
        node.global.hash(self);
        for size in [style.width, style.height] {
            size.map(f32::to_bits).hash(self);
        }
        style.collapse.map(f32::to_bits).hash(self);
        self.write_u32(style.flex.to_bits());
        self.write_u32(style.shrink.to_bits());
        self.write_u8(style.align_self.map_or(0, |value| value as u8 + 1));
        self.write_u8(style.justify_self.map_or(0, |value| value as u8 + 1));
        let (kind, size) = match style.basis {
            Basis::Auto => (0, 0.0),
            Basis::Pixels(size) => (1, size),
            Basis::Percent(size) => (2, size),
        };
        self.write_u8(kind);
        self.write_u32(size.to_bits());
        self.rules(node, true);
        if style.width.is_some() && style.height.is_some() {
            return;
        }
        self.flow(node);
        self.write_u32(style.font_size.to_bits());
        style.font.hash(self);
        style.wrap.hash(self);
        style.bold.hash(self);
        node.text.hash(self);
        if let Some(document) = &node.document {
            document.logical_text().hash(self);
        }
        self.children(node);
    }

    fn rules(&mut self, node: &Node, child: bool) {
        for rule in &node.style.rules {
            let layout = match rule.property {
                Property::Width
                | Property::Height
                | Property::Flex
                | Property::FontSize
                | Property::Bold
                | Property::AlignSelf
                | Property::JustifySelf
                | Property::Grow
                | Property::Shrink
                | Property::Basis
                | Property::BasisPercent => child,
                Property::Gap
                | Property::Padding
                | Property::PaddingX
                | Property::PaddingY
                | Property::Axis
                | Property::Align
                | Property::GridColumns
                | Property::Layout
                | Property::FlexWrap
                | Property::Justify
                | Property::AlignContent
                | Property::JustifyItems
                | Property::RowGap
                | Property::ColumnGap
                | Property::GridRows => true,
                _ => false,
            };
            if layout {
                self.write_u8(rule.property as u8);
                self.write_u8(rule.when.0);
                self.write_u32(rule.number.to_bits());
            }
        }
    }

    fn children(&mut self, node: &Node) {
        self.write_usize(node.children.len());
        for child in &node.children {
            self.footprint(child);
        }
    }
}

/// Input supplied by a layout container. The box allocated by its own
/// parent, the window size and presentation-only values are deliberately absent.
pub(crate) fn container(node: &Node) -> u64 {
    let mut hash = Digest(0xcbf2_9ce4_8422_2325);
    hash.flow(node);
    hash.rules(node, false);
    hash.children(node);
    hash.finish()
}

pub(crate) fn node(node: &Node) -> u64 {
    let mut hash = Digest(0xcbf2_9ce4_8422_2325);
    hash.footprint(node);
    hash.finish()
}
