//! Local diagnostics for both the native host and the DOM host.

use alloc::{collections::VecDeque, format, string::String, vec::Vec};

use super::{FrameCounter, TracePhase};

mod view;

pub use view::Mode;

const CAPACITY: usize = 32;
const COALESCE_MS: f64 = 1_500.0;
pub(crate) const UI_HANG_MS: f64 = 250.0;
const WORKER_HANG_MS: u64 = 1_000;
const STARTUP_SAMPLES: usize = 18;

pub const OPEN: u64 = super::TOGGLE + 48;
pub const DISMISS: u64 = OPEN + 1;
pub const CLOSE: u64 = OPEN + 2;
pub const PREVIOUS: u64 = OPEN + 3;
pub const NEXT: u64 = OPEN + 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Warning,
    Error,
    SlowFrames,
    SlowOperation,
    UiHang,
    WorkerStall,
    WorkerLag,
    RuntimeException,
    PromiseRejection,
    ResourceFailure,
    TaskFailure,
    WorkletFailure,
    BuildFailure,
    ReloadFailure,
    DuplicateKey,
}

impl Kind {
    pub fn is_error(self) -> bool {
        matches!(
            self,
            Self::Error
                | Self::UiHang
                | Self::RuntimeException
                | Self::PromiseRejection
                | Self::ResourceFailure
                | Self::TaskFailure
                | Self::WorkletFailure
                | Self::BuildFailure
                | Self::ReloadFailure
        )
    }

    fn title(self) -> &'static str {
        match self {
            Self::Warning => "Application warning",
            Self::Error => "Application error",
            Self::SlowFrames => "UI frame drop",
            Self::SlowOperation => "Slow operation",
            Self::UiHang => "UI stopped responding",
            Self::WorkerStall => "Worker stopped responding",
            Self::WorkerLag => "Worker callback rate dropped",
            Self::RuntimeException => "Runtime exception",
            Self::PromiseRejection => "Unhandled promise rejection",
            Self::ResourceFailure => "Resource failed to load",
            Self::TaskFailure => "Background task failed",
            Self::WorkletFailure => "Worklet failed",
            Self::BuildFailure => "Fast Refresh build failed",
            Self::ReloadFailure => "Fast Refresh module rejected",
            Self::DuplicateKey => "Duplicate sibling key",
        }
    }

    fn is_timing(self) -> bool {
        matches!(
            self,
            Self::SlowFrames
                | Self::SlowOperation
                | Self::UiHang
                | Self::WorkerStall
                | Self::WorkerLag
        )
    }
}

/// The source coordinate and, optionally, a small excerpt supplied by the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFrame {
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub lines: Vec<(u32, String)>,
}

impl SourceFrame {
    pub fn new(file: &str, line: u32, column: u32) -> Self {
        Self {
            file: bounded(file, 300),
            line,
            column,
            lines: Vec::new(),
        }
    }

    /// Read a few lines from explicitly supplied text. The host does no file or network I/O.
    pub fn excerpt(mut self, source: &str) -> Self {
        if self.line == 0 {
            return self;
        }
        let first = self.line.saturating_sub(2).max(1);
        self.lines = source
            .lines()
            .skip((first - 1) as usize)
            .take((self.line.saturating_add(2) - first + 1) as usize)
            .enumerate()
            .map(|(index, text)| (first + index as u32, bounded(text, 180)))
            .collect();
        self
    }

    fn sanitize(mut self) -> Self {
        self.file = bounded(&self.file, 300);
        self.lines.truncate(5);
        for (_, text) in &mut self.lines {
            *text = bounded(text, 180);
        }
        self
    }
}

/// An application warning or error sent to the host with a debug window command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub error: bool,
    pub message: String,
    pub source: Option<SourceFrame>,
}

/// The last result from a development scene reload.
pub enum RefreshStatus {
    BuildFailed(Report),
    ModuleRejected(Report),
    Applied,
}

/// The source and active scene shown by the developer menu.
#[derive(Clone, Copy, Debug)]
pub struct RefreshInfo<'a> {
    pub transport: &'static str,
    pub source: &'a str,
    pub active_module: Option<&'a str>,
}

impl Report {
    #[track_caller]
    pub fn warning(message: &str) -> Self {
        Self::caller(false, message)
    }

    #[track_caller]
    pub fn error(message: &str) -> Self {
        Self::caller(true, message)
    }

    #[track_caller]
    fn caller(error: bool, message: &str) -> Self {
        let location = core::panic::Location::caller();
        Self {
            error,
            message: bounded(message, 400),
            source: Some(SourceFrame::new(
                location.file(),
                location.line(),
                location.column(),
            )),
        }
    }

    pub fn source(mut self, source: SourceFrame) -> Self {
        self.source = Some(source);
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Timing {
    pub kind: Kind,
    pub duration_ms: f64,
    pub budget_ms: Option<f64>,
    pub missed: u32,
    pub rate: Option<f64>,
}

impl Timing {
    pub fn operation(duration_ms: f64) -> Self {
        Self {
            kind: Kind::SlowOperation,
            duration_ms,
            budget_ms: None,
            missed: 0,
            rate: None,
        }
    }
}

struct Incident {
    id: u64,
    kind: Kind,
    lane: String,
    route: String,
    message: String,
    source: Option<SourceFrame>,
    timing: Option<Timing>,
    at: f64,
    count: u32,
    resolved: bool,
}

#[derive(Default)]
pub struct Log {
    cadence: Cadence,
    items: VecDeque<Incident>,
    notice: Option<u64>,
    selected: Option<u64>,
    next: u64,
    revision: u64,
    last_stage: Option<(TracePhase, f64, f64)>,
}

impl Log {
    #[cfg(feature = "agent")]
    pub(crate) fn agent_report(&self) -> String {
        use super::agent::quote;
        let issues = self.items.iter().rev().take(24).map(|item| {
            let source = item.source.as_ref().map_or("null".into(), |source| format!(
                "{{\"file\":{},\"line\":{},\"column\":{}}}",
                quote(&source.file), source.line, source.column
            ));
            format!(
                "{{\"id\":{},\"kind\":{},\"lane\":{},\"route\":{},\"message\":{},\"source\":{source},\"count\":{},\"resolved\":{}}}",
                item.id, quote(item.kind.title()), quote(&item.lane), quote(&item.route),
                quote(&item.message), item.count, item.resolved
            )
        }).collect::<Vec<_>>().join(",");
        format!("[{issues}]")
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn report(&mut self, lane: &str, route: &str, at: f64, report: Report) {
        let kind = if report.error {
            Kind::Error
        } else {
            Kind::Warning
        };
        self.issue(kind, lane, route, at, &report.message, report.source);
    }

    pub fn issue(
        &mut self,
        kind: Kind,
        lane: &str,
        route: &str,
        at: f64,
        message: &str,
        source: Option<SourceFrame>,
    ) {
        self.record(Incident {
            id: 0,
            kind,
            lane: bounded(lane, 80),
            route: bounded(route, 120),
            message: bounded(message, 400),
            source: source.map(SourceFrame::sanitize),
            timing: None,
            at,
            count: 1,
            resolved: false,
        });
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn resolve_refresh(&mut self) {
        let mut changed = false;
        for item in &mut self.items {
            if matches!(item.kind, Kind::BuildFailure | Kind::ReloadFailure) && !item.resolved {
                item.resolved = true;
                changed = true;
                if self.notice == Some(item.id) {
                    self.notice = None;
                }
            }
        }
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn timing(
        &mut self,
        lane: &str,
        route: &str,
        at: f64,
        timing: Timing,
        detail: &str,
        source: Option<SourceFrame>,
    ) {
        if !timing.duration_ms.is_finite() || timing.duration_ms <= 0.0 {
            return;
        }
        self.record(Incident {
            id: 0,
            kind: timing.kind,
            lane: bounded(lane, 80),
            route: bounded(route, 120),
            message: bounded(detail, 400),
            source: source.map(SourceFrame::sanitize),
            timing: Some(timing),
            at,
            count: 1,
            resolved: false,
        });
    }

    pub(crate) fn callback(&mut self, lane: &str, route: &str, now: f64) {
        if let Some(timing) = self.cadence.tick(now) {
            let detail = if timing.kind == Kind::UiHang {
                "The UI loop missed callbacks while the foreground surface was active."
            } else {
                "UI callbacks missed their recent cadence. This can affect scrolling, input and animation."
            };
            let message = match self.last_stage {
                Some((phase, end, cost)) if (0.0..=160.0).contains(&(now - end)) => {
                    format!(
                        "{detail} Recent measured work: {} ({cost:.1} ms).",
                        phase.label()
                    )
                }
                _ => detail.into(),
            };
            self.timing(lane, route, now, timing, &message, None);
        }
    }

    pub(crate) fn reset_callbacks(&mut self) {
        self.cadence = Cadence::default();
        self.last_stage = None;
    }

    pub(crate) fn phase(&mut self, phase: TracePhase, route: &str, at: f64, cost: f64) {
        if !cost.is_finite()
            || !at.is_finite()
            || cost < 20.0
            || matches!(
                phase,
                TracePhase::CallbackGap
                    | TracePhase::Input
                    | TracePhase::Overlay
                    | TracePhase::Inspector
            )
        {
            return;
        }
        let end = at + cost;
        self.last_stage = Some((phase, end, cost));
        // Large enough to affect input even when the scene did not request a frame.
        if (50.0..UI_HANG_MS).contains(&cost) {
            self.timing(
                "UI",
                route,
                end,
                Timing::operation(cost),
                phase.label(),
                None,
            );
        }
    }

    fn record(&mut self, mut item: Incident) {
        if !item.at.is_finite() || item.at < 0.0 {
            return;
        }
        let previous = self.items.iter_mut().rev().find(|old| {
            old.kind == item.kind
                && !old.resolved
                && old.lane == item.lane
                && old.route == item.route
                && (old.at - item.at).abs() <= COALESCE_MS
                && if item.kind.is_timing() {
                    item.kind != Kind::SlowOperation || old.message == item.message
                } else {
                    old.message == item.message && old.source == item.source
                }
        });
        if let Some(old) = previous {
            let same_hang = old.kind == Kind::UiHang && (old.at - item.at).abs() < 140.0;
            old.at = old.at.max(item.at);
            if !same_hang {
                old.count = old.count.saturating_add(1);
            }
            if let Some(timing) = item.timing
                && old
                    .timing
                    .is_none_or(|value| timing.duration_ms >= value.duration_ms)
            {
                old.timing = Some(timing);
            }
            if old.source.is_none() && item.source.is_some() {
                old.source = item.source;
                old.message = item.message;
            }
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        if self.items.len() == CAPACITY {
            let stale = self.items.pop_front().unwrap().id;
            if self.selected == Some(stale) {
                self.selected = None;
            }
        }
        self.next += 1;
        item.id = self.next;
        // A routine warning must not hide an unread error.
        if item.kind.is_error()
            || self
                .notice_id()
                .is_none_or(|notice| !notice.kind.is_error())
        {
            self.notice = Some(item.id);
        }
        self.items.push_back(item);
        self.revision = self.revision.wrapping_add(1);
    }

    /// Returns whether the action belongs to the developer surface.
    pub fn action(&mut self, action: u64) -> bool {
        match action {
            OPEN => {
                self.selected = self
                    .notice_id()
                    .or_else(|| self.items.back())
                    .map(|item| item.id);
            }
            DISMISS => self.notice = None,
            CLOSE => self.selected = None,
            PREVIOUS | NEXT => {
                if let Some(index) = self.selected_index() {
                    let index = if action == PREVIOUS {
                        index.saturating_sub(1)
                    } else {
                        index + 1
                    };
                    if let Some(item) = self.items.get(index) {
                        self.selected = Some(item.id);
                    }
                }
            }
            _ => return false,
        }
        self.revision = self.revision.wrapping_add(1);
        true
    }

    fn selected_index(&self) -> Option<usize> {
        self.items
            .iter()
            .position(|item| Some(item.id) == self.selected)
    }

    fn notice_id(&self) -> Option<&Incident> {
        self.items.iter().find(|item| Some(item.id) == self.notice)
    }
}

/// Use the measured callback cadence, with a fast-quartile startup sample.
/// A single slow callback and a sustained dip are intentionally different cases.
#[derive(Default)]
struct Cadence {
    last: Option<f64>,
    startup: [f64; STARTUP_SAMPLES],
    learned: usize,
    budget: f64,
    burst_at: f64,
    missed: u32,
    callbacks: u32,
    worst: f64,
    reported_at: Option<f64>,
}

impl Cadence {
    fn tick(&mut self, now: f64) -> Option<Timing> {
        if !now.is_finite() || self.last.is_some_and(|last| now <= last) {
            return None;
        }
        let previous = self.last.replace(now)?;
        let gap = now - previous;
        if gap >= UI_HANG_MS {
            self.burst_at = now;
            self.missed = 0;
            self.callbacks = 0;
            self.worst = 0.0;
            return Some(Timing {
                kind: Kind::UiHang,
                duration_ms: gap,
                budget_ms: (self.budget > 0.0).then_some(self.budget),
                missed: 0,
                rate: None,
            });
        }
        if self.learned < STARTUP_SAMPLES {
            if (4.0..=38.0).contains(&gap) {
                self.startup[self.learned] = gap;
                self.learned += 1;
                if self.learned == STARTUP_SAMPLES {
                    self.startup.sort_unstable_by(f64::total_cmp);
                    self.budget = self.startup[STARTUP_SAMPLES / 4];
                    self.burst_at = now;
                }
            }
            return None;
        }
        if now - self.burst_at > 750.0 {
            self.burst_at = previous;
            self.missed = 0;
            self.callbacks = 0;
            self.worst = 0.0;
        }
        self.callbacks += 1;
        self.worst = self.worst.max(gap);
        if gap >= self.budget * 1.55 {
            self.missed += ((gap / self.budget + 0.5) as u32).saturating_sub(1);
        }
        if (self.missed >= 3 || gap >= 50.0)
            && self.reported_at.is_none_or(|at| now - at >= 1_250.0)
        {
            self.reported_at = Some(now);
            return Some(Timing {
                kind: Kind::SlowFrames,
                duration_ms: self.worst,
                budget_ms: Some(self.budget),
                missed: self.missed,
                rate: (self.callbacks >= 4)
                    .then(|| f64::from(self.callbacks) * 1_000.0 / (now - self.burst_at)),
            });
        }
        None
    }
}

/// A worker owns its timestamps. UI observation never counts delivered messages as ticks.
#[derive(Default)]
pub struct WorkerWatch {
    reported: Option<u64>,
    reported_lag: bool,
}

impl WorkerWatch {
    pub fn sample(&mut self, log: &mut Log, lane: &str, now: u64, frames: &FrameCounter) {
        let last = frames.last_callback();
        let gap = now.saturating_sub(last);
        if gap >= WORKER_HANG_MS {
            if self.reported != Some(last) {
                self.reported = Some(last);
                log.timing(
                    lane,
                    "",
                    now as f64,
                    Timing { kind: Kind::WorkerStall, ..Timing::operation(gap as f64) },
                    "The worker did not service its event-loop probe. A synchronous job can occupy the loop even while reporting progress.",
                    None,
                );
            }
            return;
        }
        let Some([older, newer]) = frames.recent_rates(now) else {
            return;
        };
        if newer >= 45 {
            self.reported_lag = false;
        } else if (1..45).contains(&older) && newer > 0 && !self.reported_lag {
            self.reported_lag = true;
            log.timing(
                lane,
                "",
                now as f64,
                Timing { kind: Kind::WorkerLag, rate: Some(f64::from(newer)), ..Timing::operation(2_000.0) },
                "The worker delivered fewer than 45 of its 60 scheduled callbacks per second in two consecutive samples.",
                None,
            );
        }
    }
}

fn bounded(text: &str, limit: usize) -> String {
    text.chars()
        .filter(|ch| !ch.is_control() || *ch == '\t')
        .take(limit)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_runs_at_half_rate_and_a_hang_are_distinct() {
        let mut log = Log::default();
        for n in 0..32 {
            log.callback("UI", "/", f64::from(n) * 16.67);
        }
        assert!(log.is_empty());
        for n in 0..4 {
            log.callback("UI", "/", 550.0 + f64::from(n) * 40.0);
        }
        assert_eq!(log.items.back().unwrap().kind, Kind::SlowFrames);
        log.callback("UI", "/", 1130.0);
        assert_eq!(log.items.back().unwrap().kind, Kind::UiHang);
        assert_eq!(log.items.back().unwrap().timing.unwrap().duration_ms, 460.0);
        log.reset_callbacks();
        log.callback("UI", "/", 300_000.0);
        assert_eq!(log.len(), 2);
    }

    #[test]
    fn repeated_warnings_do_not_reopen_a_dismissed_banner() {
        let mut log = Log::default();
        let warning = Report::warning("Same warning");
        log.report("UI", "/", 50.0, warning.clone());
        log.action(DISMISS);
        log.report("UI", "/", 150.0, warning);
        assert_eq!(log.len(), 1);
        assert!(log.notice_id().is_none());
        log.action(OPEN);
        assert_eq!(log.selected_index(), Some(0));
        assert_eq!(log.items[0].count, 2);
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn successful_refresh_clears_the_notice_and_preserves_build_history() {
        let mut log = Log::default();
        log.issue(
            Kind::BuildFailure,
            "Fast Refresh",
            "/",
            10.0,
            "Compiler error",
            None,
        );
        log.resolve_refresh();
        assert_eq!(log.mode(), Mode::Hidden);
        assert!(log.items[0].resolved);
        log.action(OPEN);
        assert_eq!(log.mode(), Mode::Details);
        log.issue(
            Kind::BuildFailure,
            "Fast Refresh",
            "/",
            100.0,
            "Compiler error",
            None,
        );
        assert_eq!(log.len(), 2);
        assert!(!log.items[1].resolved);
    }

    #[test]
    fn worker_silence_is_reported_once_per_block() {
        let mut log = Log::default();
        let mut worker = WorkerWatch::default();
        let mut frames = FrameCounter::new(0);
        worker.sample(&mut log, "Worker", 995, &frames);
        worker.sample(&mut log, "Worker", 1_100, &frames);
        worker.sample(&mut log, "Worker", 3_300, &frames);
        assert_eq!(log.len(), 1);
        frames.tick(3_400);
        worker.sample(&mut log, "Worker", 4_500, &frames);
        assert_eq!(log.len(), 2);
    }

    #[test]
    fn a_worker_can_slow_down_while_remaining_responsive() {
        let mut log = Log::default();
        let mut worker = WorkerWatch::default();
        let mut frames = FrameCounter::new(0);
        for n in 0..60 {
            frames.tick(1000 * n / 30);
        }
        worker.sample(&mut log, "Worker", 2_000, &frames);
        assert_eq!(log.items[0].kind, Kind::WorkerLag);
        assert_eq!(log.items[0].timing.unwrap().rate, Some(30.0));
    }

    #[test]
    fn watchdog_and_callback_measurements_of_the_same_hang_are_one_occurrence() {
        let mut log = Log::default();
        let timing = Timing {
            kind: Kind::UiHang,
            ..Timing::operation(410.0)
        };
        log.timing("UI", "/", 1000.0, timing, "Watchdog", None);
        log.timing("UI", "/", 1040.0, timing, "Callback timing", None);
        assert_eq!(log.items[0].count, 1);
        assert_eq!(log.len(), 1);
    }

    #[test]
    fn excerpts_have_real_line_numbers_and_bounded_context() {
        let source = SourceFrame::new("example.rs", 4, 2).excerpt("1\n2\n3\n4\n5\n6\n7\n");
        assert_eq!(
            source.lines,
            [
                (2, "2".into()),
                (3, "3".into()),
                (4, "4".into()),
                (5, "5".into()),
                (6, "6".into())
            ]
        );
    }
}
