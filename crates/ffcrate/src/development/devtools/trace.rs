use alloc::{collections::VecDeque, format, string::String, vec::Vec};
use core::fmt::Write;

const MAX_SAMPLES: usize = 8_192;
const RECENT_SAMPLES: usize = 64;

/// A wall-clock interval measured by the host on the UI thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TracePhase {
    CallbackGap,
    Input,
    Scene,
    Draw,
    Overlay,
    Inspector,
    WebUpdate,
    Update,
}

impl TracePhase {
    pub(super) const ALL: [Self; 8] = [
        Self::CallbackGap,
        Self::Input,
        Self::Scene,
        Self::Draw,
        Self::Overlay,
        Self::Inspector,
        Self::WebUpdate,
        Self::Update,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::CallbackGap => "UI callback interval",
            Self::Input => "Pointer input",
            Self::Scene => "Scene evaluation",
            Self::Draw => "Layout and paint",
            Self::Overlay => "Overlay paint",
            Self::Inspector => "Inspector snapshot",
            Self::WebUpdate => "Web update and DOM",
            Self::Update => "Action handler",
        }
    }
}

struct Span {
    phase: TracePhase,
    start: f64,
    duration: f64,
    window: u64,
}

pub(super) struct Counters {
    pub(super) memory: Option<usize>,
    pub(super) capacity: Option<usize>,
    pub(super) views: Option<(usize, usize)>,
    pub(super) threads: Vec<(String, u16)>,
}

enum Sample {
    Span(Span),
    Counters { at: f64, values: Counters },
}

struct Recording {
    start: f64,
    end: Option<f64>,
    samples: VecDeque<Sample>,
    last_counters: Option<f64>,
    dropped: usize,
}

#[derive(Default)]
pub(super) struct Trace {
    recent: [VecDeque<f32>; TracePhase::ALL.len()],
    recording: Option<Recording>,
    callback_at: Option<f64>,
    now: f64,
}

impl Trace {
    #[cfg(feature = "web")]
    pub(super) fn now(&self) -> f64 {
        self.now
    }

    pub(super) fn clock(&mut self, now: f64) {
        if now.is_finite() {
            self.now = self.now.max(now);
        }
    }

    pub(super) fn callback(&mut self, now: f64) {
        if !now.is_finite() {
            return;
        }
        if let Some(previous) = self.callback_at.replace(now)
            && now > previous
        {
            self.observe(TracePhase::CallbackGap, 0, previous, now - previous);
        }
        self.clock(now);
    }

    pub(super) fn reset_callback(&mut self) {
        self.callback_at = None;
        self.recent[TracePhase::CallbackGap as usize].clear();
    }

    pub(super) fn observe(&mut self, phase: TracePhase, window: u64, at: f64, cost: f64) {
        if !at.is_finite() || !cost.is_finite() || cost < 0.0 {
            return;
        }
        let recent = &mut self.recent[phase as usize];
        if recent.len() == RECENT_SAMPLES {
            recent.pop_front();
        }
        recent.push_back(cost as f32);
        if let Some(recording) = &mut self.recording
            && recording.end.is_none()
            && at >= recording.start
        {
            recording.push(Sample::Span(Span {
                phase,
                start: at,
                duration: cost,
                window,
            }));
        }
    }

    pub(super) fn counters_due(&self) -> bool {
        self.recording.as_ref().is_some_and(|recording| {
            recording.end.is_none()
                && recording
                    .last_counters
                    .is_none_or(|at| self.now - at >= 1_000.0)
        })
    }

    pub(super) fn counters(&mut self, values: Counters) {
        if let Some(recording) = &mut self.recording {
            recording.last_counters = Some(self.now);
            recording.push(Sample::Counters {
                at: self.now,
                values,
            });
        }
    }

    pub(super) fn timing(&self, phase: TracePhase) -> Option<(f32, f32)> {
        let mut samples: Vec<_> = self.recent[phase as usize].iter().copied().collect();
        samples.sort_unstable_by(f32::total_cmp);
        let maximum = *samples.last()?;
        let p95 = samples[(samples.len() * 95).div_ceil(100) - 1];
        Some((p95, maximum))
    }

    pub(super) fn recording(&self) -> bool {
        self.recording
            .as_ref()
            .is_some_and(|recording| recording.end.is_none())
    }

    pub(super) fn ready(&self) -> bool {
        self.recording
            .as_ref()
            .is_some_and(|recording| recording.end.is_some())
    }

    pub(super) fn toggle(&mut self, at: f64) {
        self.clock(at);
        if let Some(recording) = &mut self.recording
            && recording.end.is_none()
        {
            recording.end = Some(self.now);
        } else {
            self.recording = Some(Recording {
                start: self.now,
                end: None,
                samples: VecDeque::new(),
                last_counters: None,
                dropped: 0,
            });
        }
    }

    pub(super) fn status(&self) -> String {
        let Some(recording) = &self.recording else {
            return "Record the interaction, then copy its trace.".into();
        };
        let status = if recording.end.is_some() {
            "Recorded"
        } else {
            "Recording"
        };
        let seconds = (recording.end.unwrap_or(self.now) - recording.start) / 1000.0;
        let mut text = format!(
            "{status} · {seconds:.1}s · {} samples",
            recording.samples.len()
        );
        if recording.dropped != 0 {
            write!(text, " · {} older samples discarded", recording.dropped).unwrap();
        }
        text
    }

    pub(super) fn report(&self) -> Option<String> {
        let recording = self.recording.as_ref()?;
        let end = recording.end?;
        let mut out = String::from("{\"traceEvents\":[");
        for phase in TracePhase::ALL {
            write!(out, "{{\"ph\":\"M\",\"name\":\"thread_name\",\"pid\":1,\"tid\":{},\"args\":{{\"name\":\"{}\"}}}},", 1 + phase as usize, phase.label()).unwrap();
        }
        out.push_str("{\"ph\":\"M\",\"name\":\"process_name\",\"pid\":1,\"args\":{\"name\":\"FFCrate UI measurements\"}}");
        for sample in &recording.samples {
            match sample {
                Sample::Span(span) => {
                    write!(out, ",{{\"ph\":\"X\",\"cat\":\"ffcrate\",\"name\":\"{}\",\"pid\":1,\"tid\":{},\"ts\":{:.0},\"dur\":{:.0},\"args\":{{\"window\":{}}}}}", span.phase.label(), 1 + span.phase as usize, (span.start - recording.start) * 1000.0, span.duration * 1000.0, span.window).unwrap();
                }
                Sample::Counters { at, values } => {
                    let micros = (at - recording.start) * 1000.0;
                    if let Some(memory) = values.memory {
                        counter(
                            &mut out,
                            "Resident memory or Wasm live heap bytes",
                            micros,
                            "live",
                            memory,
                        );
                    }
                    if let Some(capacity) = values.capacity {
                        counter(
                            &mut out,
                            "Wasm linear memory capacity bytes",
                            micros,
                            "capacity",
                            capacity,
                        );
                    }
                    if let Some((drawn, mounted)) = values.views {
                        counter(&mut out, "Views", micros, "drawn", drawn);
                        counter(&mut out, "Mounted views", micros, "mounted", mounted);
                    }
                    for (name, rate) in &values.threads {
                        counter(
                            &mut out,
                            name,
                            micros,
                            "callbacksPerSecond",
                            usize::from(*rate),
                        );
                    }
                }
            }
        }
        write!(out, "],\"displayTimeUnit\":\"ms\",\"ffcrate\":{{\"version\":\"{}\",\"target\":\"{}-{}\",\"durationMs\":{:.1},\"discardedSamples\":{}}}}}", env!("CARGO_PKG_VERSION"), if cfg!(target_family = "wasm") { "wasm" } else { "native" }, platform(), end - recording.start, recording.dropped).unwrap();
        Some(out)
    }
}

impl Recording {
    fn push(&mut self, sample: Sample) {
        if self.samples.len() == MAX_SAMPLES {
            self.samples.pop_front();
            self.dropped += 1;
        }
        self.samples.push_back(sample);
    }
}

fn counter(out: &mut String, name: &str, micros: f64, key: &str, value: usize) {
    out.push_str(",{\"ph\":\"C\",\"pid\":1,\"tid\":0,\"name\":\"");
    for ch in name.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\0'..='\u{1f}' => write!(out, "\\u{:04x}", u32::from(ch)).unwrap(),
            ch => out.push(ch),
        }
    }
    write!(
        out,
        "\",\"ts\":{micros:.0},\"args\":{{\"{key}\":{value}}}}}"
    )
    .unwrap();
}

fn platform() -> &'static str {
    if cfg!(target_os = "ios") {
        "ios"
    } else if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_family = "wasm") {
        "browser"
    } else {
        "other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_bounds_history_and_ignores_work_before_start_or_after_stop() {
        let mut trace = Trace::default();
        trace.toggle(10.);
        trace.observe(TracePhase::Scene, 1, 9., 5.);
        for offset in 0..MAX_SAMPLES + 3 {
            trace.observe(TracePhase::Draw, 1, 10. + offset as f64, 12.);
        }
        assert!(trace.report().is_none());
        trace.toggle(20_000.);
        trace.observe(TracePhase::Scene, 1, 20_001., 40.);
        let report = trace.report().unwrap();
        assert!(report.contains("\"discardedSamples\":3"));
        assert!(report.contains("\"ts\":3000,\"dur\":12000"));
        assert!(!report.contains("\"ts\":0,"));
        assert!(!report.contains("\"dur\":5000"));
        assert!(!report.contains("\"dur\":40000"));
    }
}
