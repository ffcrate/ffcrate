use super::{Error, Lottie};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Loop {
    #[default]
    Once,
    Repeat,
}

/// A playback cursor. Supply elapsed monotonic time only while the host is visible.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playback {
    rate: f64,
    full_end: f64,
    start: f64,
    end: f64,
    position: f64,
    speed: f64,
    repeat: Loop,
    playing: bool,
}

impl Playback {
    pub fn new(clip: &Lottie) -> Self {
        let end = clip.duration();
        Self {
            rate: clip.frames_per_second(),
            full_end: end,
            start: 0.0,
            end,
            position: 0.0,
            speed: 1.0,
            repeat: Loop::Once,
            playing: false,
        }
    }

    pub const fn playing(&self) -> bool {
        self.playing
    }

    pub const fn position_seconds(&self) -> f64 {
        self.position
    }

    pub fn frame(&self) -> f64 {
        // The out point itself is excluded by Lottie.
        (self.position * self.rate).min((self.full_end * self.rate).next_down().max(0.0))
    }

    pub fn play(&mut self) {
        if self.speed > 0.0 && self.position >= self.end {
            self.position = self.start;
        }
        if self.speed < 0.0 && self.position <= self.start {
            self.position = self.end;
        }
        self.playing = true;
    }

    pub fn pause(&mut self) {
        self.playing = false;
    }

    pub fn set_loop(&mut self, mode: Loop) {
        self.repeat = mode;
    }

    pub fn set_speed(&mut self, speed: f64) -> Result<(), Error> {
        if !speed.is_finite() || !(0.05..=16.0).contains(&speed.abs()) {
            return Err(Error::Format);
        }
        self.speed = speed;
        Ok(())
    }

    pub fn segment(&mut self, start_seconds: f64, end_seconds: f64) -> Result<(), Error> {
        if !start_seconds.is_finite()
            || !end_seconds.is_finite()
            || start_seconds < 0.0
            || start_seconds >= end_seconds
            || end_seconds > self.full_end
        {
            return Err(Error::Frame);
        }
        self.start = start_seconds;
        self.end = end_seconds;
        self.position = self.position.clamp(self.start, self.end);
        Ok(())
    }

    pub fn seek(&mut self, seconds: f64) -> Result<(), Error> {
        if !(self.start..=self.end).contains(&seconds) {
            return Err(Error::Frame);
        }
        self.position = seconds;
        Ok(())
    }

    /// Return whether the position changed. Pause when a finite segment completes.
    pub fn tick(&mut self, seconds: f64) -> bool {
        if !self.playing || !seconds.is_finite() || seconds <= 0.0 {
            return false;
        }
        let elapsed = seconds * self.speed;
        if !elapsed.is_finite() {
            return false;
        }
        let position = self.position + elapsed;
        if !position.is_finite() {
            return false;
        }
        let next = match self.repeat {
            Loop::Repeat => {
                let span = self.end - self.start;
                let remainder = (position - self.start) % span;
                self.start
                    + if remainder < 0.0 {
                        remainder + span
                    } else {
                        remainder
                    }
            }
            Loop::Once => {
                if position <= self.start || position >= self.end {
                    self.pause();
                }
                position.clamp(self.start, self.end)
            }
        };
        let changed = next != self.position;
        self.position = next;
        changed
    }
}
