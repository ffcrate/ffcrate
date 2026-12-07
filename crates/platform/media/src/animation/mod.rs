//! Portable animation timelines for vector stickers and animated images.
pub(crate) mod archive;
mod gzip;
mod images;
mod json;
mod lottie;
mod playback;
mod theme;
#[cfg(feature = "lottie-raster")]
mod trim;
mod webp;

use alloc::collections::VecDeque;

pub use archive::DotLottie;
pub use lottie::{Lottie, Marker, Palette, Rgba};
pub use playback::{Loop, Playback};
pub use webp::{AnimatedWebP, WebPFrame};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Format,
    Limit,
    Frame,
    Decode,
}

/// Unified, weighted LRU for decoded frames. Include the asset revision, requested
/// scale and palette in the key when sharing one cache across multiple animations.
pub struct FrameCache<K, V> {
    entries: VecDeque<(K, V, usize)>,
    bytes: usize,
    capacity: usize,
}

impl<K: Eq, V> FrameCache<K, V> {
    pub fn new(capacity_bytes: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
            capacity: capacity_bytes,
        }
    }

    pub fn get(&mut self, key: &K) -> Option<&V> {
        let index = self.entries.iter().position(|entry| &entry.0 == key)?;
        let entry = self.entries.remove(index)?;
        self.entries.push_front(entry);
        self.entries.front().map(|entry| &entry.1)
    }

    pub fn insert(&mut self, key: K, value: V, bytes: usize) {
        let bytes = bytes.max(1);
        if let Some(index) = self.entries.iter().position(|entry| entry.0 == key) {
            self.bytes -= self.entries.remove(index).unwrap().2;
        }
        if bytes > self.capacity {
            return;
        }
        while self.bytes > self.capacity - bytes {
            self.bytes -= self.entries.pop_back().unwrap().2;
        }
        self.bytes += bytes;
        self.entries.push_front((key, value, bytes));
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }
}
