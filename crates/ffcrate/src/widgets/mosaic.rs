use alloc::{vec, vec::Vec};

use crate::{ImageFit, Node, Rect};

/// A justified media album. Consecutive items stay in order and each row fills
/// the available width with the supplied gap.
#[derive(Clone, Copy, Debug)]
pub struct Mosaic {
    pub width: f32,
    pub target_row_height: f32,
    pub gap: f32,
    pub max_columns: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MosaicError {
    Geometry,
    AspectRatio,
    Length,
}

#[derive(Clone, Debug)]
pub struct MosaicLayout {
    pub height: f32,
    pub tiles: Vec<Rect>,
    rows: Vec<usize>,
    width: f32,
    gap: f32,
}

impl Mosaic {
    pub fn new(width: f32) -> Self {
        Self {
            width,
            target_row_height: 145.0,
            gap: 4.0,
            max_columns: 4,
        }
    }

    /// The supplied values are natural width / height ratios.
    pub fn layout(self, aspects: &[f32]) -> Result<MosaicLayout, MosaicError> {
        if !self.width.is_finite()
            || !(1.0..=100_000.0).contains(&self.width)
            || !self.target_row_height.is_finite()
            || !(1.0..=100_000.0).contains(&self.target_row_height)
            || !self.gap.is_finite()
            || !(0.0..self.width).contains(&self.gap)
            || !(1..=12).contains(&self.max_columns)
        {
            return Err(MosaicError::Geometry);
        }
        if aspects.len() > 10_000 {
            return Err(MosaicError::Length);
        }
        if aspects
            .iter()
            .any(|ratio| !ratio.is_finite() || *ratio <= 0.0)
        {
            return Err(MosaicError::AspectRatio);
        }
        let ratios: Vec<_> = aspects.iter().map(|ratio| ratio.clamp(0.25, 4.0)).collect();
        let mut cost = vec![0.0; ratios.len() + 1];
        let mut next = vec![1; ratios.len()];
        for start in (0..ratios.len()).rev() {
            let mut best = f32::INFINITY;
            let mut total = 0.0;
            for (relative, ratio) in ratios[start..]
                .iter()
                .take(self.max_columns as usize)
                .enumerate()
            {
                let usable = self.width - (relative as f32) * self.gap;
                if usable < 1.0 {
                    break;
                }
                total += ratio;
                let height = usable / total;
                let end = start + relative + 1;
                let deviation = height / self.target_row_height - 1.0;
                let single = if relative == 0 && ratios.len() > 1 {
                    0.25
                } else {
                    0.0
                };
                let score = deviation * deviation + single + cost[end];
                if score < best {
                    best = score;
                    next[start] = end;
                }
            }
            cost[start] = best;
        }
        let mut layout = MosaicLayout {
            height: 0.0,
            tiles: Vec::with_capacity(ratios.len()),
            rows: Vec::new(),
            width: self.width,
            gap: self.gap,
        };
        let mut start = 0;
        while start < ratios.len() {
            let end = next[start];
            let row = &ratios[start..end];
            let available = self.width - self.gap * (row.len() - 1) as f32;
            let height = available / row.iter().sum::<f32>();
            let y = if start == 0 {
                0.0
            } else {
                layout.height + self.gap
            };
            let mut x = 0.0;
            for (index, ratio) in row.iter().enumerate() {
                let width = if index + 1 == row.len() {
                    self.width - x
                } else {
                    ratio * height
                };
                layout.tiles.push(Rect::new(x, y, width, height));
                x += width + self.gap;
            }
            layout.height = y + height;
            layout.rows.push(end);
            start = end;
        }
        Ok(layout)
    }
}

impl MosaicLayout {
    /// Mount the positions as ordinary FFCrate nodes. Each slot can be an
    /// image, a video preview, a Pressable, or any other component.
    pub fn view(&self, content: impl IntoIterator<Item = Node>) -> Result<Node, MosaicError> {
        let children: Vec<_> = content.into_iter().collect();
        if children.len() != self.tiles.len() {
            return Err(MosaicError::Length);
        }
        let mut children = children.into_iter();
        let mut start = 0;
        let mut result = Node::view()
            .width(self.width)
            .height(self.height)
            .gap(self.gap);
        for &end in &self.rows {
            let height = self.tiles[start].height;
            let mut row = Node::row().width(self.width).height(height).gap(self.gap);
            for (child, tile) in children
                .by_ref()
                .take(end - start)
                .zip(&self.tiles[start..end])
            {
                row = row.child(
                    Node::view()
                        .width(tile.width)
                        .height(height)
                        .clip_children()
                        .child(child.width(tile.width).height(height)),
                );
            }
            result = result.child(row);
            start = end;
        }
        Ok(result)
    }

    pub fn images<S: Into<alloc::string::String>>(
        &self,
        sources: impl IntoIterator<Item = S>,
    ) -> Result<Node, MosaicError> {
        self.view(
            sources
                .into_iter()
                .map(|source| Node::picture().src(source).fit(ImageFit::Cover)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_row_is_justified_and_the_input_order_is_stable() {
        let mosaic = Mosaic {
            width: 360.0,
            gap: 6.0,
            target_row_height: 116.0,
            max_columns: 3,
        };
        let album = mosaic.layout(&[1.4, 1.0, 0.8, 1.2, 1.9]).unwrap();
        assert_eq!(album.tiles.len(), 5);
        for &end in &album.rows {
            let last = album.tiles[end - 1];
            assert!((last.x + last.width - 360.0).abs() < 0.01);
            assert!(last.y + last.height <= album.height);
        }
    }
}
