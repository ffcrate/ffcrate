use alloc::{format, string::String};

use crate::{Align, Color, Node, Semantic, Theme};

use super::{CLOSE, DISMISS, Incident, Kind, Log, NEXT, OPEN, PREVIOUS};

const PANEL: Color = Color::rgb(19, 23, 31);
const CARD: Color = Color::rgb(27, 33, 44);
const RULE: Color = Color::rgb(59, 69, 86);
const TEXT: Color = Color::rgb(238, 241, 248);
const MUTED: Color = Color::rgb(168, 183, 203);
const AMBER: Color = Color::rgb(254, 194, 95);
const RED: Color = Color::rgb(255, 136, 151);
const HIGHLIGHT: Color = Color::rgb(68, 37, 49);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Hidden,
    Notice,
    Details,
}

impl Log {
    pub fn mode(&self) -> Mode {
        if self.selected_index().is_some() {
            Mode::Details
        } else if self.notice_id().is_some() {
            Mode::Notice
        } else {
            Mode::Hidden
        }
    }

    pub fn panel(&self) -> Option<Node> {
        if let Some(index) = self.selected_index() {
            return Some(self.details(index, &self.items[index]));
        }
        let incident = self.notice_id()?;
        let accent = accent(incident.kind);
        Some(
            Node::row()
                .theme(Theme::Dark)
                .background(PANEL)
                .border(RULE)
                .radius(7.0)
                .align(Align::Center)
                .child(Node::view().width(4.0).height(62.0).background(accent))
                .child(
                    Node::pressable()
                        .key(OPEN)
                        .action(OPEN)
                        .accessible_name("Open diagnostic details")
                        .direction(crate::Direction::Column)
                        .align(Align::Start)
                        .justify_content(crate::Distribution::Center)
                        .flex(1.0)
                        .height(62.0)
                        .padding_xy(12.0, 9.0)
                        .gap(4.0)
                        .children([
                            Node::row().align(Align::Center).gap(8.0).children([
                                label(severity(incident.kind), 10.0, accent).bold(true),
                                label("FFCrate DevTools", 10.0, MUTED),
                            ]),
                            label(summary(incident), 13.5, TEXT).bold(true),
                        ]),
                )
                .child(label("›", 20.0, MUTED).width(18.0))
                .child(button(DISMISS, "×", "Dismiss diagnostic notice").width(38.0))
                .child(Node::spacer().width(7.0)),
        )
    }

    fn details(&self, index: usize, incident: &Incident) -> Node {
        let accent = accent(incident.kind);
        let mut evidence = Node::scroll_view()
            .key(OPEN + 8 + incident.id)
            .flex(1.0)
            .gap(14.0)
            .padding(17.0)
            .child(
                Node::heading(2)
                    .text(incident.kind.title())
                    .font_size(25.0)
                    .bold(true)
                    .color(TEXT)
                    .wrap(true),
            )
            .child(label(&incident.message, 14.0, MUTED).wrap(true));
        if incident.resolved {
            evidence = evidence.child(label("Resolved by Fast Refresh", 12.0, MUTED));
        }
        if !incident.lane.is_empty() || !incident.route.is_empty() {
            evidence = evidence.child(
                label(
                    format!(
                        "{}   ·   {}",
                        incident.lane,
                        if incident.route.is_empty() {
                            "Background"
                        } else {
                            &incident.route
                        }
                    ),
                    12.0,
                    MUTED,
                )
                .wrap(true),
            );
        }
        if let Some(timing) = incident.timing {
            let mut metrics = Node::row().gap(8.0).child(metric(
                match timing.kind {
                    Kind::SlowFrames => "Longest interval",
                    Kind::WorkerLag => "Sample window",
                    _ => "Duration",
                },
                format!("{:.1} ms", timing.duration_ms),
                accent,
            ));
            if let Some(budget) = timing.budget_ms {
                metrics = metrics.child(metric("Frame budget", format!("{budget:.1} ms"), TEXT));
            }
            if timing.missed > 0 {
                metrics = metrics.child(metric("Est. missed", format!("{}", timing.missed), TEXT));
            }
            evidence = evidence.child(metrics);
            if let Some(rate) = timing.rate.filter(|rate| rate.is_finite()) {
                evidence = evidence.child(
                    label(
                        format!("Observed cadence in this sample: {rate:.0} callbacks/s"),
                        11.0,
                        MUTED,
                    )
                    .wrap(true),
                );
            }
        }
        if let Some(source) = &incident.source {
            let file = if source.line == 0 {
                source.file.clone()
            } else {
                format!("{}:{}:{}", source.file, source.line, source.column)
            };
            let mut code = Node::column()
                .semantic(Semantic::Section)
                .accessible_name("Source code")
                .background(CARD)
                .border(RULE)
                .radius(6.0)
                .child(label(file, 11.0, MUTED).wrap(true).padding_xy(14.0, 8.0));
            for (number, text) in &source.lines {
                let active = *number == source.line;
                code = code.child(
                    Node::row()
                        .background(if active { HIGHLIGHT } else { CARD })
                        .align(Align::Start)
                        .gap(11.0)
                        .padding_xy(14.0, 4.0)
                        .children([
                            label(
                                format!("{number:>3}"),
                                12.0,
                                if active { accent } else { MUTED },
                            )
                            .width(35.0)
                            .font("monospace"),
                            label(text.replace('\t', "    "), 12.0, TEXT)
                                .font("monospace")
                                .flex(1.0)
                                .wrap(true),
                        ]),
                );
            }
            evidence = evidence
                .child(label("Source", 12.0, TEXT).bold(true))
                .child(code);
        }
        Node::column()
            .theme(Theme::Dark)
            .background(PANEL)
            .border(RULE)
            .radius(10.0)
            .child(
                Node::row()
                    .semantic(Semantic::Header)
                    .align(Align::Center)
                    .padding_xy(16.0, 10.0)
                    .gap(12.0)
                    .height(53.0)
                    .background(CARD)
                    .children([
                        label(severity(incident.kind), 10.0, accent).bold(true),
                        label("FFCrate DevTools", 13.0, TEXT).bold(true).flex(1.0),
                        button(CLOSE, "Close", "Close diagnostic details"),
                    ]),
            )
            .child(evidence)
            .child(
                Node::row()
                    .align(Align::Center)
                    .padding_xy(16.0, 9.0)
                    .gap(7.0)
                    .height(51.0)
                    .background(CARD)
                    .children([
                        label(
                            history_position(index, self.len(), incident.count),
                            12.0,
                            MUTED,
                        )
                        .flex(1.0),
                        button(PREVIOUS, "‹", "Previous diagnostic")
                            .width(41.0)
                            .enabled(index > 0),
                        button(NEXT, "›", "Next diagnostic")
                            .width(41.0)
                            .enabled(index + 1 < self.len()),
                    ]),
            )
    }
}

fn severity(kind: Kind) -> &'static str {
    if kind.is_error() { "ERROR" } else { "WARNING" }
}

fn history_position(index: usize, len: usize, count: u32) -> String {
    if count > 1 {
        format!("{} of {len}  ·  ×{count}", index + 1)
    } else {
        format!("{} of {len}", index + 1)
    }
}

fn accent(kind: Kind) -> Color {
    if kind.is_error() { RED } else { AMBER }
}

fn summary(incident: &Incident) -> String {
    if let Some(timing) = incident.timing {
        if timing.kind == Kind::WorkerLag
            && let Some(rate) = timing.rate
        {
            format!("{} · {rate:.0}/s", incident.kind.title())
        } else {
            format!("{} · {:.0} ms", incident.kind.title(), timing.duration_ms)
        }
    } else if incident.message.chars().count() > 42 {
        format!("{}…", incident.message.chars().take(41).collect::<String>())
    } else {
        incident.message.clone()
    }
}

fn label(text: impl Into<String>, size: f32, color: Color) -> Node {
    Node::label().text(text).font_size(size).color(color)
}

fn button(id: u64, title: &'static str, accessibility: &'static str) -> Node {
    Node::pressable()
        .key(id)
        .action(id)
        .accessible_name(accessibility)
        .height(33.0)
        .align(Align::Center)
        .justify_content(crate::Distribution::Center)
        .padding_xy(10.0, 0.0)
        .radius(5.0)
        .background(CARD)
        .border(RULE)
        .child(label(title, 13.0, TEXT).bold(true))
}

fn metric(title: &str, value: String, color: Color) -> Node {
    Node::column()
        .background(CARD)
        .border(RULE)
        .radius(6.0)
        .flex(1.0)
        .padding(10.0)
        .gap(4.0)
        .children([
            label(title, 10.5, MUTED).wrap(true),
            label(value, 17.0, color).bold(true),
        ])
}
