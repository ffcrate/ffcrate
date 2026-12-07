use ffcrate::{
    AccessibilityAction, AccessibleRole, Dimensions, Extent, Model, Orientation, Point,
    PointerPhase, Size, ViewportSample, WindowCommand,
    system::{Operation, Reply, Request},
};
use ffcrate_night_signal::{Lesson, NightSignal};
use ffcrate_testkit::Harness;

fn host(lesson: Lesson, width: f32, height: f32) -> Harness<NightSignal> {
    let mut model = Model::default();
    model.publish_viewport(
        1,
        ViewportSample::new(
            Dimensions::new(Extent::new(width, height), 1.0),
            Orientation::default(),
        ),
    );
    Harness::new(
        NightSignal::new(lesson, "/media"),
        model,
        "/",
        Size::new(width, height),
    )
}

fn press(host: &mut Harness<NightSignal>, name: &str) {
    let id = host.find(AccessibleRole::Button, name).unwrap().id;
    host.accessible(id, AccessibilityAction::Activate).unwrap();
}

fn search(host: &mut Harness<NightSignal>, query: &str) {
    let field = host
        .find(AccessibleRole::TextField, "Search tracks")
        .unwrap()
        .id;
    host.accessible(field, AccessibilityAction::SetValue(query.into()))
        .unwrap();
}

fn request(host: &mut Harness<NightSignal>, expected: Operation) -> Request {
    let [WindowCommand::System(request)] = &host.take_commands()[..] else {
        panic!("expected a single {expected:?} request");
    };
    assert_eq!(request.operation(), expected);
    request.clone()
}

fn playing(position: &str, duration: &str) -> Reply {
    Reply::ready(
        ["playing", position, duration, duration]
            .map(str::to_owned)
            .to_vec(),
    )
}

fn drag(app: &mut Harness<NightSignal>, start: Point, end: Point, steps: u32) {
    app.pointer(PointerPhase::Down, start, 1);
    for step in 1..=steps {
        let fraction = step as f32 / steps as f32;
        app.tick(24);
        app.pointer(
            PointerPhase::Move,
            Point::new(
                start.x + (end.x - start.x) * fraction,
                start.y + (end.y - start.y) * fraction,
            ),
            1,
        );
    }
}

#[test]
fn chooses_a_mood_then_searches_by_artist() {
    let mut app = host(Lesson::Playback, 850.0, 680.0);
    press(&mut app, "Unwind");
    assert!(
        app.find(AccessibleRole::Button, "Open Relay at Dusk")
            .is_err()
    );
    search(&mut app, "current");
    assert!(app.find(AccessibleRole::Button, "Open Glass Tide").is_ok());
    search(&mut app, "atlas");
    assert!(
        app.find(AccessibleRole::Heading, "No matching mixes")
            .is_ok()
    );
}

// docs:round-trip
#[test]
fn keeps_the_query_on_back_and_saves_the_correct_mix() {
    let mut app = host(Lesson::Playback, 850.0, 680.0);
    search(&mut app, "glass");
    press(&mut app, "Open Glass Tide");
    press(&mut app, "Save mix");
    press(&mut app, "Go back");
    let field = app
        .find(AccessibleRole::TextField, "Search tracks")
        .unwrap();
    assert_eq!(field.value, "glass");
    press(&mut app, "Saved");
    assert!(app.find(AccessibleRole::Button, "Open Glass Tide").is_ok());
    assert!(app.find(AccessibleRole::Button, "Open Blue Hour").is_err());
}
// docs:end

#[test]
fn deck_uses_host_progress_and_rejects_replies_from_an_older_track() {
    let mut app = host(Lesson::Playback, 850.0, 680.0);
    press(&mut app, "Play");
    let open = request(&mut app, Operation::PlayerOpen);
    assert_eq!(open.fields()[2], "/media/relay.wav");
    app.reply(open.action, Reply::ready(vec![]));
    let status = request(&mut app, Operation::PlayerStatus);
    app.reply(status.action, playing("5400", "18000"));
    assert!(app.snapshot().text().contains("0:05 / 0:18"));
    press(&mut app, "Saved");
    assert!(app.find(AccessibleRole::Button, "Pause").is_ok());
    press(&mut app, "Next mix");
    let next = request(&mut app, Operation::PlayerOpen);
    assert_eq!(next.fields()[2], "/media/glass.wav");
    app.reply(status.action, playing("4300", "18000"));
    assert!(!app.snapshot().text().contains("0:04 / 0:18"));
    app.reply(next.action, Reply::ready(vec![]));
    let current = request(&mut app, Operation::PlayerStatus);
    app.reply(current.action, playing("2000", "16000"));
    assert!(app.snapshot().text().contains("0:02 / 0:16"));
    press(&mut app, "Pause");
    assert_eq!(
        request(&mut app, Operation::PlayerControl).fields()[1],
        "pause"
    );
}

#[test]
fn compact_room_keeps_transport_within_the_viewport() {
    let mut app = host(Lesson::Playback, 390.0, 680.0);
    for name in [
        "Open player",
        "Back 5 seconds",
        "Play",
        "Forward 5 seconds",
        "Discover",
        "Saved",
    ] {
        let frame = app.find(AccessibleRole::Button, name).unwrap().frame;
        assert!(frame.x >= 0.0 && frame.x + frame.width <= 390.0);
        assert!(frame.y >= 0.0 && frame.y + frame.height <= 680.0);
    }
    press(&mut app, "Play");
    assert_eq!(
        request(&mut app, Operation::PlayerOpen).fields()[2],
        "/media/relay.wav"
    );
}

#[test]
fn wide_player_dismisses_only_on_the_backdrop_or_its_close_button() {
    let mut app = host(Lesson::Playback, 850.0, 680.0);
    press(&mut app, "Open player");
    app.tick(300);
    let cover = app
        .find(
            AccessibleRole::Image,
            "A radio telescope against a copper desert sunset",
        )
        .unwrap()
        .frame;
    for point in [
        Point::new(cover.x + 20.0, cover.y + 20.0),
        Point::new(cover.x - 26.0, cover.y + 20.0),
    ] {
        app.pointer(PointerPhase::Down, point, 1);
        app.pointer(PointerPhase::Up, point, 1);
        assert!(app.find(AccessibleRole::Button, "Minimize player").is_ok());
    }

    let backdrop = Point::new(24.0, 94.0);
    app.pointer(PointerPhase::Down, backdrop, 1);
    app.pointer(PointerPhase::Up, backdrop, 1);
    app.tick(300);
    assert!(app.find(AccessibleRole::Button, "Open player").is_ok());

    press(&mut app, "Open player");
    app.tick(300);
    press(&mut app, "Minimize player");
    app.tick(300);
    assert!(app.find(AccessibleRole::Button, "Open player").is_ok());
}

#[test]
fn drags_the_phone_player_open_and_seeks_to_the_middle() {
    let mut app = host(Lesson::Playback, 390.0, 680.0);
    press(&mut app, "Play");
    let open = request(&mut app, Operation::PlayerOpen);
    app.reply(open.action, Reply::ready(vec![]));
    let status = request(&mut app, Operation::PlayerStatus);
    app.reply(status.action, playing("1000", "18000"));

    let frame = app
        .find(AccessibleRole::Button, "Open player")
        .unwrap()
        .frame;
    let start = Point::new(frame.x + 30.0, frame.y + frame.height / 2.0);
    let end = Point::new(start.x, start.y - 144.0);
    drag(&mut app, start, end, 12);
    app.pointer(PointerPhase::Up, end, 1);
    app.tick(300);
    assert!(app.find(AccessibleRole::Button, "Minimize player").is_ok());

    let bar = app
        .find(AccessibleRole::Progress, "Playback progress")
        .unwrap()
        .frame;
    let y = bar.y + bar.height / 2.0;
    let start = Point::new(bar.x + 28.0, y);
    let end = Point::new(bar.x + bar.width / 2.0, y);
    drag(&mut app, start, end, 8);
    app.pointer(PointerPhase::Up, end, 1);
    let seek = request(&mut app, Operation::PlayerControl);
    assert_eq!(&seek.fields()[1..3], ["seek", "9000"]);
    press(&mut app, "Minimize player");
    app.tick(300);
    assert!(app.find(AccessibleRole::Button, "Open player").is_ok());
}

#[test]
fn follows_a_downward_drag_from_the_cover_then_snaps_or_dismisses() {
    let mut app = host(Lesson::Playback, 390.0, 680.0);
    press(&mut app, "Play");
    let open = request(&mut app, Operation::PlayerOpen);
    app.reply(open.action, Reply::ready(vec![]));
    let status = request(&mut app, Operation::PlayerStatus);
    app.reply(status.action, playing("1000", "18000"));
    press(&mut app, "Open player");
    app.tick(300);

    let cover = app
        .find(
            AccessibleRole::Image,
            "A radio telescope against a copper desert sunset",
        )
        .unwrap()
        .frame;
    let start = Point::new(cover.x + cover.width / 2.0, cover.y + cover.height / 2.0);
    let panel_top = |app: &Harness<NightSignal>| {
        app.find(AccessibleRole::Button, "Minimize player")
            .unwrap()
            .frame
            .y
    };
    let top = panel_top(&app);
    for (distance, steps, phase) in [(24.0, 4, PointerPhase::Up), (84.0, 7, PointerPhase::Cancel)] {
        let end = Point::new(start.x, start.y + distance);
        drag(&mut app, start, end, steps);
        assert_eq!(panel_top(&app), top + distance);
        app.pointer(phase, end, 1);
        app.tick(300);
        assert_eq!(panel_top(&app), top);
    }

    let end = Point::new(start.x, start.y + 168.0);
    drag(&mut app, start, end, 14);
    assert_eq!(panel_top(&app), top + 168.0);
    app.pointer(PointerPhase::Up, end, 1);
    app.tick(300);
    assert!(app.find(AccessibleRole::Button, "Open player").is_ok());
    assert!(app.find(AccessibleRole::Button, "Pause").is_ok());
    assert!(app.take_commands().is_empty());
}
