use ffcrate::{
    Action, ActionKind, Button, ButtonSize, ColorRole, Date, DateTime, DateTimeFormat,
    DateTimeRangePicker, FlexWrap, MinuteStep, Model, Node, Point, RangePickerState,
    SegmentedOption, SegmentedRadioGroup, TemporalRange, Theme, Time, WindowCommand,
};
use ffcrate_charts::{
    Axis, AxisFormat, BarMode, BoxSample, Bullet, BulletBand, Candle, Cartesian, Cell, Chart,
    ChartState, ControlSeries, Domain, FlowLink, FlowNode, GeoArea, GeoMap, GeoMarker, GeoPoint,
    Heatmap, Hierarchy, Histogram, Interval, LineStyle, Network, NetworkLink, NetworkNode, Pareto,
    ParetoReason, Pie, Plot, Radar, RadarSeries, RangeSample, Sample, Sankey, Series, SeriesData,
    Slice, Surface, Timeline, Triangle, Vertex, ViolinSample, WaterfallStep, violin_density,
};

use crate::{
    appearance, card,
    catalog::{Platform, StoryView},
    label,
};

const FILTER: u64 = 75_090;
const GROUP: u64 = 75_091;
const EXAMPLE: u64 = 75_092;
const COPY_SVG: u64 = 75_093;
const COPY_CSV: u64 = 75_094;
const BASE: u64 = 75_100;
const GROUPS: [(&str, &[Example]); 5] = [
    (
        "Activity",
        &[
            Example::Timeline,
            Example::Schedule,
            Example::Trend,
            Example::Heatmap,
        ],
    ),
    (
        "Comparison",
        &[
            Example::Grouped,
            Example::Stacked,
            Example::Pareto,
            Example::Waterfall,
            Example::Kpi,
        ],
    ),
    (
        "Quality",
        &[
            Example::Scatter,
            Example::Histogram,
            Example::Box,
            Example::Violin,
            Example::Control,
        ],
    ),
    (
        "Composition",
        &[
            Example::Donut,
            Example::Treemap,
            Example::Sunburst,
            Example::Sankey,
            Example::Network,
            Example::Funnel,
            Example::Radar,
        ],
    ),
    (
        "Specialized",
        &[
            Example::Candles,
            Example::Ohlc,
            Example::Map,
            Example::Surface,
        ],
    ),
];

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Example {
    Timeline,
    Schedule,
    Trend,
    Heatmap,
    Grouped,
    Stacked,
    Pareto,
    Waterfall,
    Kpi,
    Scatter,
    Histogram,
    Box,
    Violin,
    Control,
    Donut,
    Treemap,
    Sunburst,
    Sankey,
    Network,
    Funnel,
    Radar,
    Candles,
    Ohlc,
    Map,
    Surface,
}

impl Example {
    fn name(self) -> &'static str {
        match self {
            Self::Timeline => "Project activity",
            Self::Schedule => "Plan and actual",
            Self::Trend => "Tasks completed",
            Self::Heatmap => "Heatmap",
            Self::Grouped => "Grouped bars",
            Self::Stacked => "Stacked bars",
            Self::Pareto => "Pareto",
            Self::Waterfall => "Waterfall",
            Self::Kpi => "KPI",
            Self::Scatter => "Scatter and bubbles",
            Self::Histogram => "Histogram",
            Self::Box => "Box plot",
            Self::Violin => "Violin",
            Self::Control => "Control chart",
            Self::Donut => "Donut",
            Self::Treemap => "Treemap",
            Self::Sunburst => "Sunburst",
            Self::Sankey => "Sankey",
            Self::Network => "Network",
            Self::Funnel => "Funnel",
            Self::Radar => "Radar",
            Self::Candles => "Candlesticks",
            Self::Ohlc => "OHLC",
            Self::Map => "Map",
            Self::Surface => "Surface",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Timeline => {
                "Compare completed work, reviews and blockers across projects. Drag across the plot to select a period."
            }
            Self::Schedule => {
                "Each lane shows its planned and actual time. Hover or touch an interval for its details."
            }
            Self::Trend => {
                "Compare completed work with the target and expected variation. The missing sample splits the line."
            }
            Self::Heatmap => {
                "Minutes spent in review by project and day. Select a cell for the exact value."
            }
            Self::Grouped => "Compare completed tasks with the target for each project.",
            Self::Stacked => {
                "See how review, revision and waiting time contribute to each project."
            }
            Self::Pareto => {
                "The bars rank losses by cause. The line shows their cumulative share on the right axis."
            }
            Self::Waterfall => "Follow the contributions between planned and actual margin.",
            Self::Kpi => "The small bar is actual output. The vertical marker is the goal.",
            Self::Scatter => "Compare response time and error rate. Bubble area shows sample size.",
            Self::Histogram => "Distribution of measured minutes with equal-width bins.",
            Self::Box => "Compare quartiles, median and Tukey whiskers across projects.",
            Self::Violin => {
                "The density profile shows where measured times concentrate within each project."
            }
            Self::Control => {
                "Individual measurements with center and control limits derived from the moving range."
            }
            Self::Donut => {
                "Inspect each contribution to review time. Toggle the legend to recalculate visible shares."
            }
            Self::Treemap | Self::Sunburst => {
                "Losses organized by department and cause. Select a region to see its value."
            }
            Self::Sankey => "Flow width represents the number of items moving between stages.",
            Self::Network => "Connections between project milestones.",
            Self::Funnel => "The remaining volume at each stage in the work order process.",
            Self::Radar => "Compare two projects across five measures on the same scale.",
            Self::Candles | Self::Ohlc => {
                "Compare open, high, low and close for the same five periods."
            }
            Self::Map => {
                "User-supplied regions and locations rendered together on the same coordinates."
            }
            Self::Surface => {
                "A triangulated surface projected in Rust and drawn using the same primitives as the other charts."
            }
        }
    }

    fn id(self) -> u64 {
        BASE + self as u64
    }
    fn time_based(self) -> bool {
        matches!(self, Self::Timeline | Self::Schedule | Self::Trend)
    }
}

#[derive(Clone, Copy)]
struct Options {
    example: Example,
    theme: Theme,
    width: f32,
    period: TemporalRange<DateTime>,
}

fn moment(day: u8, hour: u8, minute: u8) -> DateTime {
    DateTime::new(
        Date::new(2026, 11, day).unwrap(),
        Time::new(hour, minute).unwrap(),
    )
}

fn period() -> TemporalRange<DateTime> {
    TemporalRange::new(moment(24, 19, 0), moment(25, 7, 0)).unwrap()
}

fn time(offset_minutes: u32) -> f64 {
    moment(24, 19, 0).civil_seconds() as f64 + f64::from(offset_minutes * 60)
}

fn period_picker() -> DateTimeRangePicker {
    DateTimeRangePicker::new(FILTER, FILTER, "Reporting interval")
        .modal()
        .min(moment(24, 19, 0))
        .max(moment(25, 7, 0))
        .minute_step(MinuteStep::FIFTEEN)
}

fn selection_key(window: u64, part: &str) -> String {
    format!("charts:{window}:{part}")
}

fn selected(model: &Model, window: u64) -> (usize, Example) {
    let group = model
        .get(&selection_key(window, "group"))
        .parse::<usize>()
        .unwrap_or(0)
        .min(GROUPS.len() - 1);
    let examples = GROUPS[group].1;
    let item = model
        .get(&selection_key(window, "example"))
        .parse::<u8>()
        .ok();
    (
        group,
        examples
            .iter()
            .find(|case| Some(**case as u8) == item)
            .copied()
            .unwrap_or(examples[0]),
    )
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let (group, example) = selected(cx.model, cx.view.window);
    let period = RangePickerState::load(cx.model, cx.view.window, FILTER, period());
    let options = Options {
        example,
        theme: appearance::theme(cx.model),
        width: if cx.platform == Platform::Mobile {
            330.0
        } else {
            620.0
        },
        period: period.value(),
    };
    let state = ChartState::load(cx.model, cx.view.window, example.id());
    let mut body = Node::view()
        .gap(12.0)
        .child(
            Node::from(
                SegmentedRadioGroup::new(
                    GROUP,
                    GROUP,
                    "Chart category",
                    GROUPS.iter().enumerate().map(|(i, (name, _))| {
                        SegmentedOption::new(75_200 + i as u64, i as u64, *name)
                    }),
                )
                .size(ButtonSize::S)
                .selected(group as u64),
            )
            .flex_wrap(FlexWrap::Wrap),
        )
        .child(
            Node::from(
                SegmentedRadioGroup::new(
                    EXAMPLE,
                    EXAMPLE,
                    "Chart example",
                    GROUPS[group].1.iter().map(|case| {
                        SegmentedOption::new(75_230 + *case as u64, *case as u64, case.name())
                    }),
                )
                .size(ButtonSize::S)
                .selected(example as u64),
            )
            .flex_wrap(FlexWrap::Wrap),
        );
    if example.time_based() {
        body = body.child(
            Node::view()
                .width(376.0)
                .flex_shrink(1.)
                .child(period_picker().render(&period)),
        );
    }
    body = body
        .child(with_chart(options, |chart| {
            card(example.name(), example.description(), chart.render(&state))
        }))
        .child(Node::row().gap(6.0).flex_wrap(FlexWrap::Wrap).children([
            Node::from(Button::new(COPY_SVG, COPY_SVG, "Copy SVG").size(ButtonSize::S)),
            Node::from(Button::new(COPY_CSV, COPY_CSV, "Copy CSV").size(ButtonSize::S)),
        ]));
    let message = cx.model.get(&selection_key(cx.view.window, "notice"));
    if !message.is_empty() {
        body = body
            .child(label(message, 12.0, ColorRole::Positive).semantic(ffcrate::Semantic::Status));
    }
    vec![body]
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
    platform: Platform,
) -> bool {
    let window = action.window;
    let (active_group, example) = selected(model, window);
    match action.id {
        GROUP | EXAMPLE if action.kind == ActionKind::ItemPress => {
            if let Some(item) = action.item {
                if action.id == GROUP && item < GROUPS.len() as u64 {
                    model.set(selection_key(window, "group"), item.to_string());
                    model.set(selection_key(window, "example"), String::new());
                } else if GROUPS[active_group]
                    .1
                    .iter()
                    .any(|example| *example as u64 == item)
                {
                    model.set(selection_key(window, "example"), item.to_string());
                }
                model.set(selection_key(window, "notice"), String::new());
            }
            true
        }
        FILTER => {
            let mut state = RangePickerState::load(model, window, FILTER, period());
            let before = state.value();
            if !period_picker().update(&mut state, action, commands) {
                return false;
            }
            state.store(model, window, FILTER);
            if state.value() != before {
                for example in [Example::Timeline, Example::Schedule, Example::Trend] {
                    let mut state = ChartState::load(model, window, example.id());
                    state.set_zoom(None);
                    state.select(None);
                    state.store(model, window, example.id());
                }
            }
            true
        }
        export @ (COPY_SVG | COPY_CSV) => {
            let state = ChartState::load(model, window, example.id());
            let options = options(model, action, example, platform);
            let csv = export == COPY_CSV;
            let result = with_chart(options, |chart| {
                if csv {
                    chart.to_spreadsheet_csv()
                } else {
                    chart.to_svg(&state)
                }
            });
            commands.push(WindowCommand::CopyText(result));
            model.set(
                selection_key(window, "notice"),
                if csv { "CSV copied" } else { "SVG copied" },
            );
            true
        }
        id if id == example.id() => {
            let options = options(model, action, example, platform);
            let mut state = ChartState::load(model, window, id);
            let previous = state.clone();
            let updated = with_chart(options, |chart| chart.update(&mut state, action));
            if updated && previous != state {
                state.store(model, window, id);
            }
            updated
        }
        _ => false,
    }
}

fn options(model: &Model, action: &Action, example: Example, platform: Platform) -> Options {
    Options {
        example,
        theme: appearance::theme(model),
        // The same projection coordinates are sent with actions by both hosts.
        width: if platform == Platform::Mobile {
            330.0
        } else {
            620.0
        },
        period: RangePickerState::load(model, action.window, FILTER, period()).value(),
    }
}

fn configured(options: Options, plot: Plot<'_>) -> Chart<'_> {
    Chart::new(
        options.example.id(),
        options.example.id(),
        options.example.name(),
        plot,
    )
    .size(
        options.width,
        if options.example == Example::Kpi {
            116.0
        } else {
            286.0
        },
    )
    .theme(options.theme)
    .brush(options.example.time_based())
}

fn with_chart<R>(options: Options, use_chart: impl FnOnce(Chart<'_>) -> R) -> R {
    let time_axis = Axis::default()
        .domain(Domain::date_time(options.period))
        .format(AxisFormat::DateTime {
            format: DateTimeFormat::default(),
            show_date: false,
        });
    match options.example {
        Example::Timeline | Example::Schedule => {
            let lanes = ["Atlas", "Nova", "Cove"];
            let mut intervals = Vec::new();
            for lane in 0..lanes.len() {
                if options.example == Example::Schedule {
                    for (track, name, delay) in
                        [(0, "Plan", 0), (1, "Actual", 34 + lane as u32 * 12)]
                    {
                        intervals.push(
                            Interval::new(
                                (lane * 10 + track as usize) as u64,
                                "Design review",
                                lane,
                                time(5 + lane as u32 * 45 + delay),
                                time(275 + lane as u32 * 45 + delay),
                            )
                            .track(track)
                            .category(u64::from(track), name),
                        );
                        intervals.push(
                            Interval::new(
                                (lane * 10 + 2 + track as usize) as u64,
                                "Sleeve order",
                                lane,
                                time(300 + lane as u32 * 45 + delay),
                                time(607 + lane as u32 * 22 + delay),
                            )
                            .track(track)
                            .category(u64::from(track), name),
                        );
                    }
                } else {
                    let stop = 92 + lane as u32 * 27;
                    let clean = 322 + lane as u32 * 30;
                    for (part, first, last, name, category) in [
                        (0, 0, stop, "Activity", 0),
                        (1, stop, stop + 30, "Setup", 1),
                        (2, stop + 30, clean, "Activity", 0),
                        (3, clean, clean + 48, "Mechanical", 2),
                        (4, clean + 48, 545, "Activity", 0),
                        (5, 545, 581 + lane as u32 * 22, "Materials", 3),
                        (6, 581 + lane as u32 * 22, 720, "Activity", 0),
                    ] {
                        intervals.push(
                            Interval::new(
                                (lane * 10 + part) as u64,
                                name,
                                lane,
                                time(first),
                                time(last),
                            )
                            .category(category, name),
                        );
                    }
                }
            }
            use_chart(configured(
                options,
                Plot::Timeline(Timeline::new(&lanes, &intervals).axis(time_axis)),
            ))
        }
        Example::Trend => {
            let points: Vec<_> = (0..=1200)
                .map(|index| {
                    let x = time(index * 3 / 5);
                    let units =
                        721. + f64::from(index % 43) * 1.8 + f64::from(index / 115 % 4) * 34.;
                    if (600..630).contains(&index) {
                        Sample::gap(x)
                    } else {
                        Sample::new(x, if index == 940 { 990.0 } else { units })
                            .key(u64::from(index))
                    }
                })
                .collect();
            let plan = [
                Sample::new(time(0), 780.),
                Sample::new(time(300), 840.),
                Sample::new(time(720), 840.),
            ];
            let band = [
                RangeSample::new(time(0), 730., 820.),
                RangeSample::new(time(720), 790., 904.),
            ];
            let series = [
                Series::new(0, "Expected range", SeriesData::Band(&band)),
                Series::new(1, "Actual", SeriesData::Line(&points, LineStyle::Linear)),
                Series::new(2, "Target", SeriesData::Line(&plan, LineStyle::StepAfter)),
            ];
            use_chart(configured(
                options,
                Plot::Cartesian(Cartesian::new(&series).x(time_axis)),
            ))
        }
        Example::Heatmap => {
            let cells = [
                Cell::new(0, 0, 14.),
                Cell::new(1, 0, 62.),
                Cell::new(2, 0, 23.),
                Cell::new(0, 1, 90.),
                Cell::new(1, 1, 37.),
                Cell::new(2, 1, 24.),
                Cell::new(0, 2, 18.),
                Cell::new(1, 2, 15.),
                Cell::new(2, 2, 43.),
            ];
            use_chart(configured(
                options,
                Plot::Heatmap(
                    Heatmap::new(
                        &["Morning", "Evening", "Night"],
                        &["Atlas", "Nova", "Cove"],
                        &cells,
                    )
                    .values(true),
                ),
            ))
        }
        Example::Grouped | Example::Stacked => {
            let a = [
                Sample::new(0., 80.),
                Sample::new(1., 89.),
                Sample::new(2., 102.),
            ];
            let b = [
                Sample::new(0., 68.),
                Sample::new(1., 106.),
                Sample::new(2., 98.),
            ];
            let c = [
                Sample::new(0., 18.),
                Sample::new(1., 35.),
                Sample::new(2., 24.),
            ];
            let stacked = options.example == Example::Stacked;
            let mode = if stacked {
                BarMode::Stacked
            } else {
                BarMode::Grouped
            };
            let series = [
                Series::new(
                    0,
                    if stacked { "Process" } else { "Plan" },
                    SeriesData::Bars(&a, mode),
                ),
                Series::new(
                    1,
                    if stacked { "Mechanical" } else { "Actual" },
                    SeriesData::Bars(&b, mode),
                ),
                Series::new(2, "Materials", SeriesData::Bars(&c, mode)),
            ];
            use_chart(configured(
                options,
                Plot::Cartesian(
                    Cartesian::new(&series[..if stacked { 3 } else { 2 }])
                        .x(Axis::categories(&["Atlas", "Nova", "Cove"]))
                        .horizontal(stacked),
                ),
            ))
        }
        Example::Pareto => {
            let pareto = Pareto::new(&[
                ParetoReason {
                    label: "Process",
                    value: 72.,
                },
                ParetoReason {
                    label: "Mechanical",
                    value: 51.,
                },
                ParetoReason {
                    label: "Materials",
                    value: 84.,
                },
                ParetoReason {
                    label: "Electronics",
                    value: 21.,
                },
                ParetoReason {
                    label: "Personnel",
                    value: 14.,
                },
            ])
            .unwrap();
            let labels = pareto.labels();
            let series = [
                Series::new(
                    0,
                    "Minutes",
                    SeriesData::Bars(&pareto.bars, BarMode::Grouped),
                ),
                Series::new(
                    1,
                    "Cumulative share",
                    SeriesData::Line(&pareto.cumulative, LineStyle::Linear),
                )
                .secondary(true),
            ];
            use_chart(configured(
                options,
                Plot::Cartesian(
                    Cartesian::new(&series)
                        .x(Axis::categories(&labels))
                        .secondary_y(
                            Axis::default()
                                .domain(Domain::UNIT)
                                .format(AxisFormat::Percent),
                        ),
                ),
            ))
        }
        Example::Waterfall => {
            let steps = [
                WaterfallStep::change(0., 122.),
                WaterfallStep::change(1., -24.),
                WaterfallStep::change(2., -13.),
                WaterfallStep::change(3., 8.),
                WaterfallStep::total(4.),
            ];
            let series = [Series::new(0, "Margin", SeriesData::Waterfall(&steps))];
            use_chart(configured(
                options,
                Plot::Cartesian(Cartesian::new(&series).x(Axis::categories(&[
                    "Plan",
                    "Expenses",
                    "Revisions",
                    "Credits",
                    "Actual",
                ]))),
            ))
        }
        Example::Kpi => {
            let palette = ffcrate_charts::ChartColors::for_theme(options.theme);
            let bands = [
                BulletBand {
                    end: 60.,
                    color: palette.negative.with_alpha(45),
                },
                BulletBand {
                    end: 85.,
                    color: palette.series[4].with_alpha(62),
                },
                BulletBand {
                    end: 120.,
                    color: palette.positive.with_alpha(65),
                },
            ];
            use_chart(
                configured(
                    options,
                    Plot::Bullet(
                        Bullet::new(82., 92., Domain::new(0., 120.).unwrap()).bands(&bands),
                    ),
                )
                .legend(false),
            )
        }
        Example::Scatter => {
            let a: Vec<_> = (0..28)
                .map(|i| {
                    Sample::new(72. + f64::from(i) * 2.2, 3. + f64::from(i % 8) * 1.25)
                        .weight(f64::from(3 + i * 2 % 31))
                })
                .collect();
            let b: Vec<_> = (0..17)
                .map(|i| Sample::new(65. + f64::from(i) * 3.1, 4. + f64::from(i % 7) * 1.12))
                .collect();
            let series = [
                Series::new(0, "Atlas", SeriesData::Bubble(&a)),
                Series::new(1, "Nova", SeriesData::Scatter(&b)),
            ];
            use_chart(configured(
                options,
                Plot::Cartesian(
                    Cartesian::new(&series).x(Axis::default().title("Response time (ms)")),
                ),
            ))
        }
        Example::Histogram => {
            let values = observations();
            let histogram = Histogram::new(&values, 10, None).unwrap();
            let points = histogram.samples();
            let series = [Series::new(
                0,
                "Observations",
                SeriesData::Bars(&points, BarMode::Grouped),
            )];
            use_chart(configured(
                options,
                Plot::Cartesian(
                    Cartesian::new(&series)
                        .x(Axis::default().domain(histogram.domain()).title("Minutes")),
                ),
            ))
        }
        Example::Box | Example::Violin => {
            let values = observations();
            let groups = [&values[..40], &values[40..80], &values[80..]];
            let axis = Axis::categories(&["Morning", "Evening", "Night"]);
            if options.example == Example::Box {
                let boxes = core::array::from_fn::<_, 3, _>(|i| {
                    BoxSample::from_observations(i as f64, groups[i]).unwrap()
                });
                let series = [Series::new(0, "Minutes", SeriesData::BoxPlot(&boxes))];
                use_chart(configured(
                    options,
                    Plot::Cartesian(Cartesian::new(&series).x(axis)),
                ))
            } else {
                let density = groups.map(|values| violin_density(values, 29, Some(3.5)).unwrap());
                let profiles = core::array::from_fn::<_, 3, _>(|i| ViolinSample {
                    x: i as f64,
                    density: &density[i],
                });
                let series = [Series::new(0, "Minutes", SeriesData::Violin(&profiles))];
                use_chart(configured(
                    options,
                    Plot::Cartesian(Cartesian::new(&series).x(axis)),
                ))
            }
        }
        Example::Control => {
            let values = [
                9.8, 10.1, 10.4, 10.2, 10.17, 9.6, 10.03, 10.4, 11.2, 10.0, 9.7, 10.1, 10.0, 10.4,
                9.91,
            ];
            let spc = ControlSeries::individuals(&values).unwrap();
            let colors = ffcrate_charts::ChartColors::for_theme(options.theme);
            let series = [
                Series::new(
                    0,
                    "Measurements",
                    SeriesData::Line(&spc.values, LineStyle::Linear),
                ),
                Series::new(1, "Center", SeriesData::Rule(spc.limits.center)),
                Series::new(2, "Lower control limit", SeriesData::Rule(spc.limits.lower))
                    .color(colors.negative),
                Series::new(3, "Upper control limit", SeriesData::Rule(spc.limits.upper))
                    .color(colors.negative),
            ];
            use_chart(configured(
                options,
                Plot::Cartesian(Cartesian::new(&series).x(Axis::default().title("Sample"))),
            ))
        }
        Example::Donut | Example::Funnel => {
            let slices = if options.example == Example::Donut {
                [
                    Slice::new(0, "Material", 41.),
                    Slice::new(1, "Process", 23.),
                    Slice::new(2, "Mechanical", 16.),
                    Slice::new(3, "Setup", 12.),
                ]
            } else {
                [
                    Slice::new(0, "Scheduled", 126.),
                    Slice::new(1, "Started", 110.),
                    Slice::new(2, "Complete", 94.),
                    Slice::new(3, "Released", 75.),
                ]
            };
            use_chart(configured(
                options,
                if options.example == Example::Donut {
                    Plot::Pie(Pie::new(&slices).hole(0.52))
                } else {
                    Plot::Funnel(&slices)
                },
            ))
        }
        Example::Treemap | Example::Sunburst => {
            let print = [
                Hierarchy::leaf(11, "Material", 44.),
                Hierarchy::leaf(12, "Make-ready", 18.),
            ];
            let finish = [
                Hierarchy::leaf(31, "Feeder", 29.),
                Hierarchy::leaf(32, "Adjustment", 15.),
                Hierarchy::leaf(33, "Review", 9.),
            ];
            let nodes = [
                Hierarchy::branch(1, "Research", &print),
                Hierarchy::leaf(2, "Cove", 24.),
                Hierarchy::branch(3, "Finishing", &finish),
            ];
            use_chart(configured(
                options,
                if options.example == Example::Treemap {
                    Plot::Treemap(&nodes)
                } else {
                    Plot::Sunburst(&nodes)
                },
            ))
        }
        Example::Sankey => {
            let nodes = [
                FlowNode {
                    id: 0,
                    name: "Board",
                    column: 0,
                },
                FlowNode {
                    id: 1,
                    name: "Research",
                    column: 1,
                },
                FlowNode {
                    id: 2,
                    name: "Coating",
                    column: 1,
                },
                FlowNode {
                    id: 3,
                    name: "Good output",
                    column: 2,
                },
                FlowNode {
                    id: 4,
                    name: "Revisions",
                    column: 2,
                },
            ];
            let links = [
                (0, 1, 75.),
                (0, 2, 25.),
                (1, 3, 67.),
                (1, 4, 8.),
                (2, 3, 20.),
                (2, 4, 5.),
            ]
            .into_iter()
            .enumerate()
            .map(|(id, (source, target, value))| FlowLink {
                id: id as u64,
                source,
                target,
                value,
            })
            .collect::<Vec<_>>();
            use_chart(configured(
                options,
                Plot::Sankey(Sankey::new(&nodes, &links)),
            ))
        }
        Example::Network => {
            let nodes = ["Brief", "Draft", "Review", "Approval", "Delivery"]
                .into_iter()
                .enumerate()
                .map(|(id, label)| NetworkNode {
                    id: id as u64,
                    label,
                    position: if id == 2 {
                        Some(Point::new(0.52, 0.46))
                    } else {
                        None
                    },
                    weight: 1.0 + (id % 3) as f32,
                    color: None,
                })
                .collect::<Vec<_>>();
            let links = [(0, 1), (1, 2), (1, 3), (2, 3), (2, 4), (3, 4)].map(|(source, target)| {
                NetworkLink {
                    source,
                    target,
                    weight: 1.5,
                }
            });
            use_chart(configured(
                options,
                Plot::Network(Network::new(&nodes, &links)),
            ))
        }
        Example::Radar => {
            let series = [
                RadarSeries {
                    id: 0,
                    label: "Morning",
                    values: &[0.83, 0.70, 0.90, 0.65, 0.78],
                    color: None,
                },
                RadarSeries {
                    id: 1,
                    label: "Night",
                    values: &[0.70, 0.93, 0.84, 0.78, 0.65],
                    color: None,
                },
            ];
            use_chart(configured(
                options,
                Plot::Radar(Radar::new(
                    &["Volume", "Quality", "Speed", "Changeover", "Uptime"],
                    &series,
                )),
            ))
        }
        Example::Candles | Example::Ohlc => {
            let samples = [
                Candle::new(0., 91., 99., 86., 95.),
                Candle::new(1., 95., 102., 89., 92.),
                Candle::new(2., 92., 108., 89., 105.),
                Candle::new(3., 105., 112., 101., 109.),
                Candle::new(4., 109., 111., 94., 98.),
            ];
            let data = if options.example == Example::Candles {
                SeriesData::Candlestick(&samples)
            } else {
                SeriesData::Ohlc(&samples)
            };
            let series = [Series::new(0, "Price", data)];
            use_chart(configured(
                options,
                Plot::Cartesian(
                    Cartesian::new(&series)
                        .x(Axis::categories(&["Mon", "Tue", "Wed", "Thu", "Fri"])),
                ),
            ))
        }
        Example::Map => {
            let a = [
                GeoPoint::new(35., 50.),
                GeoPoint::new(37., 50.),
                GeoPoint::new(37., 51.2),
                GeoPoint::new(35.7, 52.),
            ];
            let b = [
                GeoPoint::new(37., 50.),
                GeoPoint::new(39., 50.4),
                GeoPoint::new(39., 52.),
                GeoPoint::new(37., 51.2),
            ];
            let c = [
                GeoPoint::new(35.7, 52.),
                GeoPoint::new(37., 51.2),
                GeoPoint::new(39., 52.),
                GeoPoint::new(37.6, 53.),
            ];
            let areas = [
                GeoArea {
                    id: 0,
                    name: "Zone A",
                    polygon: &a,
                    value: 25.,
                },
                GeoArea {
                    id: 1,
                    name: "Zone B",
                    polygon: &b,
                    value: 54.,
                },
                GeoArea {
                    id: 2,
                    name: "Zone C",
                    polygon: &c,
                    value: 39.,
                },
            ];
            let markers = [GeoMarker {
                id: 0,
                name: "Field office",
                point: GeoPoint::new(38., 50.8),
                value: 54.,
            }];
            use_chart(configured(
                options,
                Plot::Map(GeoMap::new(&areas).markers(&markers)),
            ))
        }
        Example::Surface => {
            let mut vertices = Vec::new();
            let mut faces = Vec::new();
            for y in 0..11 {
                for x in 0..11 {
                    let (dx, dy) = (f64::from(x) - 5., f64::from(y) - 5.);
                    let z = (1. - (dx * dx + dy * dy) / 49.).max(0.04) * (1. + f64::from(x) * 0.03);
                    vertices.push(Vertex::new(f64::from(x), f64::from(y), z));
                    if x > 0 && y > 0 {
                        let i = (y * 11 + x) as usize;
                        faces.extend([Triangle([i - 12, i - 1, i]), Triangle([i - 12, i, i - 11])]);
                    }
                }
            }
            use_chart(configured(
                options,
                Plot::Surface(Surface::new(&vertices, &faces)),
            ))
        }
    }
}

fn observations() -> Vec<f64> {
    (0..120)
        .map(|i| 12. + f64::from((i * 13) % 19) * 0.64 + f64::from(i / 40) * 4.5)
        .collect()
}
