use ffcrate::{
    Canvas, Color, Event, Graphic, ImageFit, Key, Modifiers, Node, Point, PointerEvent,
    PointerPhase, Rect, Size, Ui,
};
use ffcrate_charts::{
    Axis, BarMode, Cartesian, Chart, ChartState, ControlSeries, Domain, Histogram, LineStyle,
    MarkId, Pareto, ParetoReason, Pie, Sample, Scale, Series, SeriesData, Slice,
};

#[test]
fn scales_round_trip_and_a_date_time_window_crosses_midnight() {
    let positive = Domain::new(1., 1000.).unwrap();
    let scaled = Scale::Log.unit(positive, 10.).unwrap();
    assert!((scaled - 1. / 3.).abs() < 1e-10);
    assert!((Scale::Log.value(positive, scaled).unwrap() - 10.).abs() < 1e-10);
    assert_eq!(Scale::Log.unit(positive, 0.), None);
    let first = "2026-11-24T23:45".parse().unwrap();
    let last = "2026-11-25T00:30".parse().unwrap();
    let window = Domain::date_time(ffcrate::TemporalRange::new(first, last).unwrap());
    assert_eq!(window.span(), 2700.);
    assert_eq!(
        ffcrate::DateTime::from_civil_seconds(window.max() as u64),
        Some(last)
    );
}

#[test]
fn decimation_preserves_peaks_and_gaps_within_the_visible_domain() {
    let mut samples = (0..400)
        .map(|x| Sample::new(f64::from(x), 20.))
        .collect::<Vec<_>>();
    samples[215] = Sample::new(215., 77.);
    samples[220] = Sample::gap(220.);
    let series = [Series::new(
        5,
        "Output",
        SeriesData::Line(&samples, LineStyle::Linear),
    )];
    let chart = Chart::new(
        1,
        2,
        "History",
        Cartesian::new(&series)
            .axes(false)
            .x(Axis::default().domain(Domain::new(200., 235.).unwrap())),
    )
    .point_budget(12);
    let state = ChartState::default();
    let frame = chart.prepare(&state);
    assert!(frame.marks().any(|mark| mark.id == MarkId::new(5, 215)));
    assert!(
        frame
            .marks()
            .all(|mark| (200..=235).contains(&mark.id.item))
    );
    let drawing = frame.drawing(&state);
    assert_eq!(
        drawing
            .graphics()
            .iter()
            .filter(|g| matches!(g, Graphic::Path { .. }))
            .count(),
        2
    );
}

#[test]
fn percentage_stacks_keep_negative_and_positive_baselines_separate() {
    let a = [Sample::new(0., 3.), Sample::new(1., -6.)];
    let b = [Sample::new(0., 9.), Sample::new(1., -2.)];
    let series = [
        Series::new(4, "A", SeriesData::Bars(&a, BarMode::Percent)),
        Series::new(8, "B", SeriesData::Bars(&b, BarMode::Percent)),
    ];
    let chart = Chart::new(1, 2, "Contribution", Cartesian::new(&series));
    let mut state = ChartState::default();
    let frame = chart.prepare(&state);
    assert!(
        frame
            .mark(MarkId::new(4, 0))
            .unwrap()
            .value
            .ends_with("25.0%")
    );
    assert!(
        frame
            .mark(MarkId::new(4, 1))
            .unwrap()
            .value
            .ends_with("75.0%")
    );
    state.set_visible(8, false);
    let frame = chart.prepare(&state);
    assert!(
        frame
            .mark(MarkId::new(4, 0))
            .unwrap()
            .value
            .ends_with("100.0%")
    );
    assert!(frame.mark(MarkId::new(8, 0)).is_none());
}

#[test]
fn statistical_helpers_count_boundary_samples_and_compute_control_limits() {
    let hist = Histogram::new(&[0., 0.5, 1.0, f64::NAN, 1.1], 2, Some(Domain::UNIT)).unwrap();
    assert_eq!(hist.excluded, 2);
    assert_eq!((hist.bins()[0].count, hist.bins()[1].count), (1, 2));
    let pareto = Pareto::new(&[
        ParetoReason {
            label: "B",
            value: 3.,
        },
        ParetoReason {
            label: "A",
            value: 9.,
        },
    ])
    .unwrap();
    assert_eq!(pareto.labels(), ["A", "B"]);
    assert_eq!(pareto.cumulative[0].y, Some(0.75));
    assert_eq!(pareto.cumulative[1].y, Some(1.0));
    let chart = ControlSeries::individuals(&[8., 10., 12.]).unwrap();
    assert_eq!(chart.limits.center, 10.0);
    assert_eq!(chart.range_limits.center, 2.0);
    assert!((chart.limits.upper - (10. + 6. / 1.128)).abs() < 1e-10);
    let chart = ControlSeries::subgroups(&[&[8.0, 10.0], &[10.0, 12.0]]).unwrap();
    assert_eq!(chart.limits.center, 10.0);
    assert!((chart.limits.upper - 13.76).abs() < 1e-10);
}

#[test]
fn donut_hit_testing_excludes_the_hole_and_export_escapes_user_labels() {
    let slices = [
        Slice::new(1, "Line \"A\"", 9.),
        Slice::new(2, "<Line & B>", 3.),
    ];
    let chart = Chart::new(1, 2, "Shift <A>", Pie::new(&slices).hole(0.55)).size(360., 240.);
    let state = ChartState::default();
    let frame = chart.prepare(&state);
    let mark = frame.mark(MarkId::new(1, 0)).unwrap();
    assert_eq!(frame.hit_test(mark.position).unwrap().id, mark.id);
    assert!(frame.hit_test(Point::new(180., 120.)).is_none());
    assert!(
        chart
            .to_svg(&state)
            .contains("<title>Shift &lt;A&gt;</title>")
    );
    assert!(chart.to_csv().contains("\"Line \"\"A\"\"\""));
}

#[test]
fn spreadsheet_export_marks_labels_but_retains_negative_values() {
    let slices = [Slice::new(1, "+North", -9.)];
    let chart = Chart::new(1, 2, "Shift", Pie::new(&slices));
    assert!(chart.to_csv().contains("\"+North\""));
    let clipboard = chart.to_spreadsheet_csv();
    assert!(clipboard.contains("\"'+North\""));
    assert!(clipboard.contains("\"-9\""));
}

#[derive(Default)]
struct Recording {
    polygons: usize,
}

impl Canvas for Recording {
    fn fill(&mut self, _: Rect, _: Color, _: f32) {}
    fn fill_polygon(&mut self, _: &[Point], _: Color) {
        self.polygons += 1;
    }
    fn text(&mut self, _: Point, _: &str, _: &str, _: f32, _: bool, _: Color) {}
    fn measure_text(&mut self, text: &str, _: &str, _: f32, _: bool) -> f32 {
        text.len() as f32 * 6.
    }
    fn image(&mut self, _: Rect, _: &str, _: ImageFit) {}
    fn push_clip(&mut self, _: Rect) {}
    fn pop_clip(&mut self) {}
}

#[test]
fn native_pointer_and_keyboard_use_the_same_mark_geometry_as_the_export() {
    let slices = [Slice::new(1, "A", 3.), Slice::new(2, "B", 1.)];
    let chart = Chart::new(10, 11, "Selection", Pie::new(&slices))
        .legend(false)
        .toolbar(false)
        .size(320., 200.);
    let mut state = ChartState::default();
    let frame = chart.prepare(&state);
    let point = frame.mark(MarkId::new(2, 0)).unwrap().position;
    let mut canvas = Recording::default();
    let mut ui = Ui::new();
    let page = Node::view()
        .padding(25.)
        .child(chart.render_prepared(&frame, &state));
    ui.paint(&page, Size::new(370., 250.), &mut canvas);
    assert_eq!(canvas.polygons, 2);
    let pointer = Point::new(point.x + 25., point.y + 25.);
    for (phase, stamp) in [(PointerPhase::Down, 10), (PointerPhase::Up, 11)] {
        for action in ui
            .event(Event::Pointer(PointerEvent::new(1, phase, pointer, stamp)))
            .actions
        {
            assert!(chart.update_prepared(&frame, &mut state, &action));
        }
    }
    assert_eq!(state.selected(), Some(MarkId::new(2, 0)));
    let key = Event::Key {
        key: Key::Home,
        modifiers: Modifiers::default(),
    };
    for action in ui.event(key).actions {
        assert!(chart.update(&mut state, &action));
    }
    assert_eq!(state.selected(), Some(MarkId::new(1, 0)));
}
