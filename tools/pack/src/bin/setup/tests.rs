use super::*;
use ffcrate::{
    Canvas, Color, Event, ImageFit, Key, Modifiers, Point, PointerEvent, PointerPhase, Rect, Size,
    Ui,
    ota::{PackageProgress, SourceProgress},
};

const SIZE: Size = Size::new(480.0, 334.0);

#[derive(Default)]
struct Probe {
    clips: Vec<Rect>,
    labels: Vec<(String, bool)>,
    origins: std::collections::BTreeMap<String, Point>,
}

impl Canvas for Probe {
    fn fill(&mut self, _: Rect, _: Color, _: f32) {}

    fn text(&mut self, at: Point, text: &str, _: &str, _: f32, bold: bool, _: Color) {
        self.origins.insert(text.to_owned(), at);
        if self.clips.last().is_none_or(|clip| clip.contains(at)) {
            self.labels.push((text.to_owned(), bold));
        }
    }

    fn measure_text(&mut self, text: &str, _: &str, size: f32, _: bool) -> f32 {
        text.chars().count() as f32 * size * 0.52
    }

    fn image(&mut self, _: Rect, _: &str, _: ImageFit) {}

    fn push_clip(&mut self, area: Rect) {
        self.clips.push(
            self.clips
                .last()
                .map_or(area, |clip| clip.intersection(area)),
        );
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }
}

fn setup(license: Option<String>) -> Setup {
    Setup {
        name: "Test application".into(),
        offline: true,
        local: false,
        license,
        timeline: SharedValue::new(Timeline::new(0)),
        launch_after_close: SharedValue::new(false),
    }
}

fn click(ui: &mut Ui, x: f32, y: f32) -> Vec<Action> {
    let point = Point::new(x, y);
    ui.event(Event::Pointer(PointerEvent::new(
        1,
        PointerPhase::Down,
        point,
        2,
    )));
    ui.event(Event::Pointer(PointerEvent::new(
        1,
        PointerPhase::Up,
        point,
        3,
    )))
    .actions
}

#[test]
fn desktop_shortcut_is_selected_by_default_and_can_be_disabled() {
    let view = View {
        window: 1,
        route: "setup".into(),
    };
    let size = Size::new(480.0, 366.0);
    for keep_shortcut in [true, false] {
        let mut scene = setup(None);
        scene.local = true;
        let mut model = Model::default();
        model.set("phase", "ready");
        model.set("language", "ru");
        let mut canvas = Probe::default();
        let mut ui = Ui::new();
        let mut commands = Vec::new();
        ui.paint(&scene.view(&model, &view), size, &mut canvas);
        let label = Text::CreateDesktopShortcut.get(Locale::Ru);
        assert!(canvas.labels.iter().any(|(text, _)| text == label));
        if !keep_shortcut {
            let checkbox = canvas.origins[label];
            for action in click(&mut ui, checkbox.x + 3.0, checkbox.y + 3.0) {
                scene.update(&mut model, &action, &mut commands);
            }
            assert_eq!(model.get(DESKTOP_OPTION), "no");
            ui.paint(&scene.view(&model, &view), size, &mut canvas);
        }
        for action in click(&mut ui, 430.0, 341.0) {
            scene.update(&mut model, &action, &mut commands);
        }
        assert!(
            commands.contains(&WindowCommand::Worklet(WorkletCommand::Run {
                lane: WORKER,
                input: if keep_shortcut {
                    INSTALL_WITH_DESKTOP
                } else {
                    "install"
                }
                .into(),
            }))
        );
        assert!(!scene.launch_after_close.snapshot());
    }
}

#[test]
fn launch_is_armed_only_after_success_and_can_be_disabled_before_close() {
    let view = View {
        window: 1,
        route: "setup".into(),
    };
    let size = Size::new(480.0, 366.0);
    let mut scene = setup(None);
    scene.local = true;
    let mut model = Model::default();
    model.set("phase", "ready");
    let mut canvas = Probe::default();
    let mut ui = Ui::new();
    let mut commands = Vec::new();
    ui.paint(&scene.view(&model, &view), size, &mut canvas);
    let mut completion = click(&mut ui, 430.0, 341.0).pop().unwrap();
    scene.update(&mut model, &completion, &mut commands);
    completion.id = WORKER;
    completion.kind = ActionKind::WorkletFailed;
    scene.update(&mut model, &completion, &mut commands);
    assert!(!scene.launch_after_close.snapshot());

    model.set("phase", "installing");
    completion.kind = ActionKind::WorkletSucceeded;
    scene.update(&mut model, &completion, &mut commands);
    assert_eq!(model.get("phase"), "done");
    assert!(scene.launch_after_close.snapshot());

    ui.paint(&scene.view(&model, &view), size, &mut canvas);
    let checkbox = canvas.origins[Text::RunAfterSetupCloses.get(Locale::En)];
    for action in click(&mut ui, checkbox.x + 3.0, checkbox.y + 3.0) {
        scene.update(&mut model, &action, &mut commands);
    }
    assert!(!scene.launch_after_close.snapshot());
    ui.paint(&scene.view(&model, &view), size, &mut canvas);
    for action in click(&mut ui, 430.0, 341.0) {
        scene.update(&mut model, &action, &mut commands);
    }
    assert!(commands.contains(&WindowCommand::Quit));
    assert!(!scene.launch_after_close.snapshot());
}

#[test]
fn license_requires_reaching_the_end_and_accepting() {
    let scene = setup(Some("A paragraph of the test agreement.\n".repeat(80)));
    let view = View {
        window: 1,
        route: "setup".into(),
    };
    let mut model = Model::default();
    let mut ui = Ui::new();
    let mut canvas = Probe::default();
    ui.paint(&scene.view(&model, &view), SIZE, &mut canvas);
    assert!(ui.event(Event::Tick(1)).actions.is_empty());
    assert!(click(&mut ui, 430.0, 309.0).is_empty());

    ui.event(Event::Wheel {
        position: Point::new(60.0, 133.0),
        dx: 0.0,
        dy: 45.0,
    });
    ui.paint(&scene.view(&model, &view), SIZE, &mut canvas);
    assert!(ui.event(Event::Tick(4)).actions.is_empty());
    click(&mut ui, 60.0, 133.0);
    assert!(
        ui.event(Event::Key {
            key: Key::End,
            modifiers: Modifiers::default()
        })
        .redraw
    );
    ui.paint(&scene.view(&model, &view), SIZE, &mut canvas);
    let reached = ui.event(Event::Tick(5)).actions;
    assert_eq!(reached.len(), 1);
    assert_eq!(
        (reached[0].id, reached[0].kind),
        (LICENSE_END, ActionKind::ScrollEnd)
    );
    let mut commands = Vec::new();
    scene.update(&mut model, &reached[0], &mut commands);
    assert_eq!(scene.phase(&model), "license");
    ui.paint(&scene.view(&model, &view), SIZE, &mut canvas);
    assert!(ui.event(Event::Tick(6)).actions.is_empty());
    for action in click(&mut ui, 430.0, 309.0) {
        scene.update(&mut model, &action, &mut commands);
    }
    assert_eq!(model.get("license.accepted"), "yes");
    assert!(commands.is_empty());
}

#[test]
fn a_license_that_fits_reaches_the_end_on_first_layout() {
    let scene = setup(Some("Short test agreement.".into()));
    let view = View {
        window: 1,
        route: "setup".into(),
    };
    let model = Model::default();
    let mut ui = Ui::new();
    ui.paint(&scene.view(&model, &view), SIZE, &mut Probe::default());
    let actions = ui.event(Event::Tick(1)).actions;
    assert_eq!(actions.len(), 1);
    assert_eq!(
        (actions[0].id, actions[0].kind),
        (LICENSE_END, ActionKind::ScrollEnd)
    );
}

#[test]
fn progress_window_follows_the_current_step_and_clips_to_three_rows() {
    let mut timeline = Timeline::new(0);
    let mut ui = Ui::new();
    let mut canvas = Probe::default();
    ui.paint(
        &timeline.view(true, false, false, Locale::En),
        SIZE,
        &mut canvas,
    );
    assert_eq!(
        canvas.labels,
        [
            ("Check bundled package".into(), true),
            ("Copy package".into(), false),
            ("Verify package integrity".into(), false),
        ]
    );
    timeline.package(PackageProgress::Transfer {
        bytes: 20,
        total: 80,
    });
    timeline.package(PackageProgress::Verify);
    ui.paint(
        &timeline.view(true, false, false, Locale::En),
        SIZE,
        &mut canvas,
    );
    assert!(ui.event(Event::Tick(110)).redraw);
    canvas.labels.clear();
    ui.event(Event::Tick(230));
    ui.paint(
        &timeline.view(true, false, false, Locale::En),
        SIZE,
        &mut canvas,
    );
    let stages: Vec<_> = canvas
        .labels
        .iter()
        .filter(|(title, _)| !title.contains('·'))
        .cloned()
        .collect();
    assert_eq!(
        stages,
        [
            ("Copy package".into(), false),
            ("Verify package integrity".into(), true),
            ("Install package".into(), false),
        ]
    );
    timeline.install(InstallProgress::Apply);
    timeline.finish();
    ui.set_reduced_motion(true);
    canvas.labels.clear();
    ui.paint(
        &timeline.view(true, false, false, Locale::En),
        SIZE,
        &mut canvas,
    );
    assert!(canvas.labels.contains(&("Complete".into(), true)));
    assert!(!canvas.labels.iter().any(|(text, _)| text == "Copy package"));
}

#[test]
fn all_active_and_completed_mirrors_fit_inside_the_setup_window() {
    use ffcrate::ota::Version;
    use std::time::Duration;

    let mut scene = setup(None);
    scene.offline = false;
    let mut timeline = Timeline::new(16);
    for index in 0..8 {
        timeline.source(SourceProgress {
            index,
            version: Some(Version(1, 0, 0, 0)),
            elapsed: Duration::from_millis(560),
        });
    }
    scene.timeline.set(timeline);
    let view = View {
        window: 1,
        route: "setup".into(),
    };
    let mut model = Model::default();
    model.set("phase", "preparing");
    let mut canvas = Probe::default();
    Ui::new().paint(
        &scene.view(&model, &view),
        Size::new(480.0, 380.0),
        &mut canvas,
    );
    for number in 1..=16 {
        let state = if number <= 8 {
            "560\u{a0}ms"
        } else {
            "Checking"
        };
        let label = format!("{number} · {state}");
        assert!(
            canvas.labels.iter().any(|(text, _)| text == &label),
            "mirror {number} was clipped"
        );
    }
}

#[test]
fn package_store_choice_is_forwarded_to_the_install_job() {
    let scene = setup(None);
    let mut timeline = scene.timeline.snapshot();
    timeline.volumes = vec![
        InstallVolume {
            path: r"C:\Program Files\WindowsApps".into(),
            is_default: true,
        },
        InstallVolume {
            path: r"D:\WindowsApps".into(),
            is_default: false,
        },
    ];
    scene.timeline.set(timeline);
    let view = View {
        window: 1,
        route: "setup".into(),
    };
    let mut model = Model::default();
    model.set("phase", "location");
    let mut commands = Vec::new();
    let mut ui = Ui::new();
    let mut canvas = Probe::default();
    ui.paint(&scene.view(&model, &view), SIZE, &mut canvas);
    for action in click(&mut ui, 180.0, 144.0) {
        scene.update(&mut model, &action, &mut commands);
    }
    assert_eq!(model.get("volume"), r"D:\WindowsApps");
    ui.paint(&scene.view(&model, &view), SIZE, &mut canvas);
    for action in click(&mut ui, 430.0, 309.0) {
        scene.update(&mut model, &action, &mut commands);
    }
    assert!(
        commands.contains(&WindowCommand::Worklet(WorkletCommand::Run {
            lane: WORKER,
            input: format!("install\n{}", r"D:\WindowsApps"),
        }))
    );
}

#[test]
fn changing_language_during_install_preserves_the_window_state() {
    let scene = setup(None);
    let view = View {
        window: 1,
        route: "setup".into(),
    };
    let mut model = Model::default();
    model.set("phase", "installing");
    model.set("version", "2.5.0");
    let mut canvas = Probe::default();
    let mut ui = Ui::new();
    let mut commands = Vec::new();
    ui.paint(&scene.view(&model, &view), SIZE, &mut canvas);
    for action in click(&mut ui, 46.0, 309.0) {
        scene.update(&mut model, &action, &mut commands);
    }
    assert_eq!(model.get("language.open"), "yes");

    canvas.labels.clear();
    ui.paint(&scene.view(&model, &view), SIZE, &mut canvas);
    for language in Locale::ALL {
        assert!(
            canvas
                .labels
                .iter()
                .any(|(label, _)| label == language.name())
        );
    }
    let choice = canvas.origins[Locale::ZhHans.name()];
    for action in click(&mut ui, choice.x + 3.0, choice.y + 4.0) {
        scene.update(&mut model, &action, &mut commands);
    }
    assert_eq!(model.get("language"), "zh-Hans");
    assert_eq!(model.get("language.open"), "");
    assert_eq!(model.get("phase"), "installing");
    assert_eq!(model.get("version"), "2.5.0");
    assert!(commands.is_empty());

    canvas.labels.clear();
    ui.paint(&scene.view(&model, &view), SIZE, &mut canvas);
    assert!(
        canvas
            .labels
            .iter()
            .any(|(label, _)| label == "正在安装 Test application")
    );
}

#[test]
fn the_installer_mirrors_its_actions_when_switching_to_an_rtl_locale() {
    let scene = setup(None);
    let view = View {
        window: 1,
        route: "setup".into(),
    };
    let mut model = Model::default();
    model.set("phase", "ready");
    let mut canvas = Probe::default();
    let mut ui = Ui::new();
    ui.paint(&scene.view(&model, &view), SIZE, &mut canvas);
    assert!(canvas.origins["English"].x < canvas.origins[Text::Install.get(Locale::En)].x);

    model.set("language", Locale::Ar.tag());
    ui.paint(&scene.view(&model, &view), SIZE, &mut canvas);
    assert!(canvas.origins[Locale::Ar.name()].x > canvas.origins[Text::Install.get(Locale::Ar)].x);
    let language = canvas.origins[Locale::Ar.name()];
    let mut commands = Vec::new();
    for action in click(&mut ui, language.x + 2.0, language.y + 4.0) {
        scene.update(&mut model, &action, &mut commands);
    }
    ui.paint(&scene.view(&model, &view), SIZE, &mut canvas);
    let hebrew = canvas.origins[Locale::He.name()];
    for action in click(&mut ui, hebrew.x + 2.0, hebrew.y + 4.0) {
        scene.update(&mut model, &action, &mut commands);
    }
    assert_eq!(locale(&model), Locale::He);
    assert_eq!(model.get("phase"), "ready");
    assert!(commands.is_empty());
}
