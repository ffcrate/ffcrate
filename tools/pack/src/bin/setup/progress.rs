use ffcrate::{
    Align, Animate, ColorRole, Node, Progress, Semantic, Track, Transition,
    ota::{InstallProgress, InstallVolume, PackageProgress, SourceProgress},
};
use ffcrate_pack::localization::{Locale, Text};
use std::time::{Duration, Instant};

const ROW_HEIGHT: f32 = 26.0;
const VISIBLE_STEPS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Source,
    Transfer,
    Verify,
    Install,
    Complete,
}

impl Step {
    const ALL: [Self; 5] = [
        Self::Source,
        Self::Transfer,
        Self::Verify,
        Self::Install,
        Self::Complete,
    ];

    fn label(self, offline: bool) -> Text {
        match self {
            Self::Source if offline => Text::CheckBundled,
            Self::Source => Text::CheckSources,
            Self::Transfer if offline => Text::CopyPackage,
            Self::Transfer => Text::DownloadPackage,
            Self::Verify => Text::CheckIntegrity,
            Self::Install => Text::InstallPackage,
            Self::Complete => Text::Complete,
        }
    }
}

#[derive(Clone)]
struct Transfer {
    bytes: u64,
    total: u64,
    elapsed: Duration,
}

impl Transfer {
    fn time_left(&self) -> Option<Duration> {
        if self.bytes == 0 || self.bytes >= self.total || self.elapsed < Duration::from_millis(600)
        {
            return None;
        }
        let seconds =
            self.elapsed.as_secs_f64() * (self.total - self.bytes) as f64 / self.bytes as f64;
        Duration::try_from_secs_f64(seconds.ceil()).ok()
    }

    fn remaining(&self) -> u64 {
        self.total.saturating_sub(self.bytes)
    }
}

#[derive(Clone)]
pub(super) struct Timeline {
    step: Step,
    started: Instant,
    completed: [Option<Duration>; Step::ALL.len()],
    transfer: Option<Transfer>,
    mirrors: Vec<Option<SourceProgress>>,
    applying: bool,
    webview2_status: Option<Text>,
    pub(super) local_application: bool,
    pub(super) volumes: Vec<InstallVolume>,
}

impl Timeline {
    pub(super) fn new(source_count: usize) -> Self {
        Self {
            step: Step::Source,
            started: Instant::now(),
            completed: [None; Step::ALL.len()],
            transfer: None,
            mirrors: vec![None; source_count],
            applying: false,
            webview2_status: None,
            local_application: false,
            volumes: Vec::new(),
        }
    }

    pub(super) fn reset(&mut self) {
        *self = Self {
            local_application: self.local_application,
            ..Self::new(self.mirrors.len())
        };
    }

    pub(super) fn source(&mut self, progress: SourceProgress) {
        if let Some(mirror) = self.mirrors.get_mut(progress.index) {
            *mirror = Some(progress);
        }
    }

    pub(super) fn package(&mut self, progress: PackageProgress) {
        match progress {
            PackageProgress::Transfer { bytes, total } => {
                if self.step != Step::Transfer || bytes == 0 {
                    self.enter(Step::Transfer);
                    self.started = Instant::now();
                    self.completed[Step::Transfer as usize] = None;
                    self.completed[Step::Verify as usize] = None;
                }
                self.transfer = Some(Transfer {
                    bytes,
                    total,
                    elapsed: self.started.elapsed(),
                });
            }
            PackageProgress::Verify => self.enter(Step::Verify),
        }
    }

    pub(super) fn staged(&mut self) {
        self.finish_step();
    }

    pub(super) fn install(&mut self, progress: InstallProgress) {
        self.enter(Step::Install);
        self.applying = progress == InstallProgress::Apply;
        self.webview2_status = None;
    }

    #[cfg(all(windows, feature = "webview2-runtime"))]
    pub(super) fn install_webview2(&mut self, status: Text) {
        self.enter(Step::Install);
        self.webview2_status = Some(status);
    }

    fn install_status(&self) -> Text {
        self.webview2_status
            .unwrap_or(match (self.local_application, self.applying) {
                (true, true) => Text::ApplyingApplication,
                (true, false) => Text::RecheckingApplication,
                (false, true) => Text::ApplyingSigned,
                (false, false) => Text::RecheckingSigned,
            })
    }

    pub(super) fn finish(&mut self) {
        self.enter(Step::Complete);
    }

    fn finish_step(&mut self) {
        self.completed[self.step as usize].get_or_insert_with(|| self.started.elapsed());
    }

    fn enter(&mut self, step: Step) {
        if self.step != step {
            self.finish_step();
            self.step = step;
            self.started = Instant::now();
        }
    }

    pub(super) fn view(&self, offline: bool, busy: bool, failed: bool, locale: Locale) -> Node {
        let mut body = Node::column().gap(7.0);
        if busy {
            body = body.child(self.progress(locale));
        }
        body = body.child(self.steps(offline, failed, locale));
        if busy && self.step == Step::Source && self.mirrors.len() > 1 {
            body = body.child(self.mirrors(locale));
        }
        body
    }

    fn progress(&self, locale: Locale) -> Node {
        let mut bar = Progress::new(104)
            .label(Text::Progress.get(locale))
            .loading(true);
        let mut status = Node::row().align(Align::Center).gap(6.0);
        if self.step == Step::Transfer
            && let Some(transfer) = &self.transfer
        {
            bar = bar.value(transfer.bytes as f32 / transfer.total as f32);
            let mut remaining = Text::Remaining.render(
                locale,
                &[("size", &file_size(transfer.remaining(), locale))],
            );
            if let Some(eta) = transfer.time_left() {
                remaining.push_str(&format!(" · ~{}", elapsed(eta, locale)));
            }
            status = status.children([
                Node::label()
                    .text(format!(
                        "{} / {}",
                        file_size(transfer.bytes, locale),
                        file_size(transfer.total, locale)
                    ))
                    .semantic(Semantic::Status)
                    .font_size(12.0)
                    .color_role(ColorRole::Secondary),
                Node::spacer().flex(1.0),
                Node::label()
                    .text(remaining)
                    .font_size(12.0)
                    .color_role(ColorRole::Secondary),
            ]);
        } else if self.step == Step::Install {
            status = status.child(
                Node::label()
                    .text(self.install_status().get(locale))
                    .semantic(Semantic::Status)
                    .font_size(12.0)
                    .color_role(ColorRole::Secondary),
            );
        }
        Node::column().gap(5.0).child(status).child(bar)
    }

    fn steps(&self, offline: bool, failed: bool, locale: Locale) -> Node {
        let active = self.step as usize;
        let start = active
            .saturating_sub(1)
            .min(Step::ALL.len() - VISIBLE_STEPS);
        let rows = Step::ALL.map(|step| {
            let index = step as usize;
            let current = step == self.step;
            let color = if current && failed {
                ColorRole::Danger
            } else if current {
                ColorRole::Text
            } else if index < active {
                ColorRole::Muted
            } else {
                ColorRole::Secondary
            };
            let mut row = Node::row()
                .height(ROW_HEIGHT)
                .padding_xy(8.0, 0.0)
                .gap(8.0)
                .align(Align::Center)
                .radius(6.0)
                .child(
                    Node::label()
                        .text(step.label(offline).get(locale))
                        .font_size(12.0)
                        .bold(current)
                        .color_role(color),
                );
            if current {
                row = row.background_role(ColorRole::AccentSoft);
            }
            if let Some(time) = self.completed[index] {
                let detail = if step == Step::Transfer {
                    self.transfer.as_ref().map_or_else(
                        || elapsed(time, locale),
                        |transfer| {
                            format!(
                                "{} · {}",
                                file_size(transfer.bytes, locale),
                                elapsed(time, locale)
                            )
                        },
                    )
                } else {
                    elapsed(time, locale)
                };
                row = row.children([
                    Node::spacer().flex(1.0),
                    Node::label().text(detail).font_size(11.0).color_role(color),
                ]);
            } else if current
                && step == Step::Transfer
                && let Some(transfer) = &self.transfer
                && transfer.elapsed >= Duration::from_millis(600)
                && transfer.bytes > 0
            {
                let rate = (transfer.bytes as f64 / transfer.elapsed.as_secs_f64()) as u64;
                row = row.children([
                    Node::spacer().flex(1.0),
                    Node::label()
                        .text(format!("{}/s", file_size(rate, locale)))
                        .font_size(11.0)
                        .color_role(ColorRole::Secondary),
                ]);
            }
            row
        });
        Node::column()
            .height(VISIBLE_STEPS as f32 * ROW_HEIGHT)
            .child(
                Node::column()
                    .key(106)
                    .height(Step::ALL.len() as f32 * ROW_HEIGHT)
                    .translate(0.0, -(start as f32 * ROW_HEIGHT))
                    .transition(Transition::new(Animate::TranslateY, 220))
                    .children(rows),
            )
    }

    fn mirrors(&self, locale: Locale) -> Node {
        let columns = self.mirrors.len().min(4);
        Node::grid()
            .columns((0..columns).map(|_| Track::Fr(1.0)))
            .gap(4.0)
            .children(self.mirrors.iter().enumerate().map(|(index, mirror)| {
                let (status, color) = match mirror {
                    None => (Text::Checking.get(locale).into(), ColorRole::Secondary),
                    Some(progress) if progress.version.is_some() => {
                        (elapsed(progress.elapsed, locale), ColorRole::Positive)
                    }
                    Some(_) => (Text::Unavailable.get(locale).into(), ColorRole::Danger),
                };
                Node::column()
                    .height(21.0)
                    .padding_xy(5.0, 3.0)
                    .radius(4.0)
                    .background_role(ColorRole::Field)
                    .child(
                        Node::label()
                            .text(format!("{} · {status}", locale.unsigned(index as u64 + 1)))
                            .font_size(10.0)
                            .color_role(color),
                    )
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_progress_does_not_claim_a_signed_package() {
        let mut timeline = Timeline::new(0);
        assert_eq!(
            timeline.install_status().get(Locale::En),
            Text::RecheckingSigned.get(Locale::En)
        );
        timeline.local_application = true;
        timeline.reset();
        assert_eq!(
            timeline.install_status().get(Locale::En),
            Text::RecheckingApplication.get(Locale::En)
        );
        timeline.install(InstallProgress::Apply);
        assert_eq!(
            timeline.install_status().get(Locale::En),
            Text::ApplyingApplication.get(Locale::En)
        );
    }
}

fn file_size(bytes: u64, locale: Locale) -> String {
    let (value, unit) = match bytes {
        0..=1_023 => (locale.unsigned(bytes), "B"),
        1_024..=1_048_575 => (locale.decimal(bytes as f64 / 1_024.0, 1), "KiB"),
        1_048_576..=1_073_741_823 => (locale.decimal(bytes as f64 / 1_048_576.0, 1), "MiB"),
        _ => (locale.decimal(bytes as f64 / 1_073_741_824.0, 2), "GiB"),
    };
    format!("{value} {unit}")
}

fn elapsed(duration: Duration, locale: Locale) -> String {
    let seconds = duration.as_secs();
    let number = |value| locale.unsigned(value);
    match seconds {
        0 => Text::DurationMs.render(
            locale,
            &[("n", &number(duration.as_millis().max(1) as u64))],
        ),
        1..=59 => {
            Text::DurationSec.render(locale, &[("n", &locale.decimal(duration.as_secs_f64(), 1))])
        }
        60..=3_599 => Text::DurationMin.render(
            locale,
            &[("m", &number(seconds / 60)), ("s", &number(seconds % 60))],
        ),
        _ => Text::DurationHour.render(
            locale,
            &[
                ("h", &number(seconds / 3_600)),
                ("m", &number(seconds % 3_600 / 60)),
            ],
        ),
    }
}
