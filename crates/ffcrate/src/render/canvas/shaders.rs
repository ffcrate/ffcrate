use alloc::collections::BTreeMap;

use crate::shader::{DrawStatus, Effect};

fn instance_key(_node: u64) -> u64 {
    #[cfg(target_has_atomic = "64")]
    {
        use core::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }
    #[cfg(not(target_has_atomic = "64"))]
    {
        _node.max(1)
    }
}

struct Clock {
    instance: u64,
    effect: Effect,
    time: f64,
    updated: u64,
    speed: f32,
    seen: bool,
}

#[derive(Default)]
pub(super) struct Shaders {
    clocks: BTreeMap<u64, Clock>,
    pending: bool,
    moving: bool,
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    epoch: u64,
}

impl Shaders {
    pub(super) fn begin(&mut self) {
        self.pending = false;
        self.moving = false;
        #[cfg(all(feature = "desktop", target_os = "macos"))]
        {
            self.epoch = crate::shader::redraw_epoch();
        }
        for clock in self.clocks.values_mut() {
            clock.seen = false;
        }
    }

    pub(super) fn time(&mut self, key: u64, effect: Effect, speed: f32, now: u64) -> (u64, f32) {
        let speed = if speed.is_finite() { speed } else { 0.0 };
        if speed == 0.0 && !self.clocks.contains_key(&key) {
            return (0, 0.0);
        }
        let initial = || Clock {
            instance: instance_key(key),
            effect,
            time: 0.0,
            updated: now,
            speed,
            seen: true,
        };
        let clock = self.clocks.entry(key).or_insert_with(initial);
        if clock.effect != effect {
            *clock = initial();
        }
        clock.time += now.saturating_sub(clock.updated) as f64 * 0.001 * f64::from(clock.speed);
        clock.updated = now;
        clock.speed = speed;
        clock.seen = true;
        (clock.instance, clock.time as f32)
    }

    pub(super) fn painted(&mut self, status: DrawStatus, speed: f32) {
        self.pending |= matches!(status, DrawStatus::Pending | DrawStatus::Drawing);
        self.moving |= status != DrawStatus::Unavailable && speed.is_finite() && speed != 0.0;
    }

    pub(super) fn end(&mut self) {
        self.clocks.retain(|_, clock| clock.seen);
    }

    pub(super) fn needs_frame(&self) -> bool {
        #[cfg(all(feature = "desktop", target_os = "macos"))]
        if self.pending && self.epoch != crate::shader::redraw_epoch() {
            return true;
        }
        self.moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_and_resume_keep_phase_until_the_shader_unmounts() {
        let mut shaders = Shaders::default();
        let effect = Effect::Orbits;
        let (instance, time) = shaders.time(1, effect, 1.0, 250);
        assert_ne!(instance, 0);
        assert_eq!(time, 0.0);
        assert_eq!(shaders.time(1, effect, 0.0, 1250), (instance, 1.0));
        assert_eq!(shaders.time(1, effect, 1.0, 9250), (instance, 1.0));
        assert_eq!(shaders.time(1, effect, 1.0, 9750), (instance, 1.5));
        shaders.begin();
        shaders.end();
        assert_eq!(shaders.time(1, effect, 1.0, 10000).1, 0.0);
    }
}
