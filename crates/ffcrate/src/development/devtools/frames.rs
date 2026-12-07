use alloc::{collections::VecDeque, vec::Vec};

const SECOND: u64 = 1_000;
const HISTORY: usize = 36;

/// Measures callbacks that actually ran on a thread. Use one monotonic clock
/// in milliseconds for recording callbacks and taking snapshots.
pub struct FrameCounter {
    start: u64,
    last: Option<u64>,
    windows: VecDeque<(u64, u16)>,
}

impl FrameCounter {
    pub fn new(now_ms: u64) -> Self {
        Self {
            start: now_ms,
            last: None,
            windows: VecDeque::new(),
        }
    }

    pub fn tick(&mut self, now_ms: u64) {
        if now_ms < self.start || self.last.is_some_and(|last| now_ms < last) {
            return;
        }
        self.last = Some(now_ms);
        let window = (now_ms - self.start) / SECOND;
        if let Some((second, count)) = self.windows.back_mut()
            && *second == window
        {
            *count = count.saturating_add(1);
            return;
        }
        if self.windows.len() == HISTORY + 1 {
            self.windows.pop_front();
        }
        self.windows.push_back((window, 1));
    }

    pub fn last_callback(&self) -> u64 {
        self.last.unwrap_or(self.start)
    }

    pub(super) fn recent_rates(&self, now_ms: u64) -> Option<[u16; 2]> {
        let completed = now_ms.saturating_sub(self.start) / SECOND;
        let first = completed.checked_sub(2)?;
        let mut rates = [0; 2];
        for &(window, count) in self.windows.iter().rev() {
            if window < first {
                break;
            }
            if window < completed {
                rates[(window - first) as usize] = count;
            }
        }
        Some(rates)
    }

    /// One value for each completed second. A stalled thread has zero callbacks
    /// in missing windows, even if it has not returned to its event loop yet.
    pub fn history(&self, now_ms: u64) -> Vec<u16> {
        let completed = now_ms.saturating_sub(self.start) / SECOND;
        let first = completed.saturating_sub(HISTORY as u64);
        let mut rates = alloc::vec![0; (completed - first) as usize];
        for &(window, count) in &self.windows {
            if (first..completed).contains(&window) {
                rates[(window - first) as usize] = count;
            }
        }
        rates
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn second(counter: &mut FrameCounter, start: u64, rate: u64) {
        for callback in 0..rate {
            counter.tick(start + callback * SECOND / rate);
        }
    }

    #[test]
    fn idle_callbacks_keep_their_rate_without_rendering_or_running_jobs() {
        let mut counter = FrameCounter::new(800);
        second(&mut counter, 800, 60);
        second(&mut counter, 1_800, 120);
        assert!(counter.history(1_799).is_empty());
        assert_eq!(counter.history(2_800), [60, 120]);
    }

    #[test]
    fn a_stall_is_visible_before_recovery_and_missed_callbacks_are_never_replayed() {
        let mut counter = FrameCounter::new(0);
        second(&mut counter, 0, 60);
        counter.tick(1_000);
        assert_eq!(counter.history(3_000), [60, 1, 0]);
        second(&mut counter, 3_000, 60);
        assert_eq!(counter.history(4_000), [60, 1, 0, 60]);
        assert_eq!(counter.history(120_000), [0; HISTORY]);
    }
}
