use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use ffcrate::{
    Action, DeepLinks, FlingDirection, Gesture, GestureComposition, GestureConfig, GestureDetector,
    GesturePhase, GestureRange, Model, Node, Point, PointerEvent, PointerPhase, Scene, View,
    WindowCommand,
    hooks::{Context, ImperativeRef, Scope, StoreSignal},
    routing::{Route, recognize},
};

fn view() -> View {
    View {
        window: 4,
        route: "/".into(),
    }
}

#[test]
fn context_is_lexical_including_nested_children_during_ssr() {
    static COLOR: Context<u8> = Context::new("tests.color", || 3);
    Scope::render(&Model::default(), &view(), 1, |cx| {
        assert_eq!(*cx.use_context(&COLOR), 3);
        cx.provide_context(&COLOR, 7, |cx| {
            cx.child("leaf", |cx| {
                assert_eq!(*cx.use_context(&COLOR), 7);
                cx.provide_context(&COLOR, 11, |cx| {
                    assert_eq!(*cx.use_context(&COLOR), 11);
                });
                assert_eq!(*cx.use_context(&COLOR), 7);
                Node::label()
            });
        });
        assert_eq!(*cx.use_context(&COLOR), 3);
        Node::label()
    });
}

struct Hooks {
    subscriber: Rc<RefCell<Option<StoreSignal>>>,
    data: Rc<Cell<u8>>,
    mounted: Cell<bool>,
    output: ImperativeRef<u8>,
    observed: Cell<u8>,
}

impl Scene for Hooks {
    fn view(&self, model: &Model, view: &View) -> Node {
        if !self.mounted.get() {
            return Node::label();
        }
        Scope::render(model, view, 42, |cx| {
            let subscriber = self.subscriber.clone();
            let data = self.data.clone();
            let value = cx.use_sync_external_store(
                "feed",
                (),
                move |wake| {
                    subscriber.replace(Some(wake));
                    Box::new(move || {
                        subscriber.replace(None);
                    })
                },
                move || data.get(),
                || 0,
            );
            self.observed.set(value);
            cx.use_imperative_handle("handle", &self.output, value, move || value);
            cx.use_debug_value("feed status", || format!("revision {value}"));
            Node::label().text(value.to_string())
        })
    }

    fn update(&self, _: &mut Model, _: &Action, _: &mut Vec<WindowCommand>) {}
}

#[test]
fn store_subscribes_after_commit_and_handles_a_change_between_read_and_commit() {
    let scene = Hooks {
        subscriber: Rc::default(),
        data: Rc::new(Cell::new(7)),
        mounted: Cell::new(true),
        output: ImperativeRef::default(),
        observed: Cell::default(),
    };
    let (model, view) = (Model::default(), view());
    let mut commands = Vec::new();
    scene.view(&model, &view);
    assert_eq!(scene.observed.get(), 0);
    assert!(scene.subscriber.borrow().is_none());
    model.render(&scene, &view);
    assert_eq!(scene.observed.get(), 7);
    assert!(scene.output.current().is_none());
    assert!(scene.subscriber.borrow().is_none());

    scene.data.set(8);
    scene.commit(&model, &view, &mut commands);
    assert_eq!(*scene.output.current().unwrap(), 7);
    assert!(scene.take_invalidation(&model, view.window));
    assert!(!scene.take_invalidation(&model, view.window));

    model.render(&scene, &view);
    scene.commit(&model, &view, &mut commands);
    assert_eq!(*scene.output.current().unwrap(), 8);
    let signal = scene.subscriber.borrow().clone().unwrap();
    std::thread::spawn(move || {
        signal.notify();
        signal.notify();
    })
    .join()
    .unwrap();
    assert!(scene.take_invalidation(&model, view.window));
    assert!(!scene.take_invalidation(&model, view.window));

    scene.mounted.set(false);
    model.render(&scene, &view);
    scene.commit(&model, &view, &mut commands);
    assert!(scene.subscriber.borrow().is_none());
    assert!(scene.output.current().is_none());
}

#[cfg(feature = "web")]
#[test]
fn first_browser_frame_uses_the_server_snapshot_and_reconciles_after_subscription() {
    let scene = Hooks {
        subscriber: Rc::default(),
        data: Rc::new(Cell::new(7)),
        mounted: Cell::new(true),
        output: ImperativeRef::default(),
        observed: Cell::default(),
    };
    let mut session = ffcrate::web::Session::new(scene, Model::default(), view());
    assert!(session.hydrate().contains("\"0\""));
    session.commit();
    assert!(session.tick(32).is_some());
    assert!(session.render().contains("\"7\""));
}

#[test]
fn paths_choose_static_then_named_and_decode_once() {
    let routes = [
        Route::new("/orders/*rest/", "3313", 3),
        Route::new("/orders/:id/", "3323", 2),
        Route::new("/orders/new/", "3333", 1),
    ];
    assert_eq!(recognize(&routes, "/orders/new").unwrap().route.page, 1);
    assert_eq!(
        recognize(&routes, "/orders/%D0%90/").unwrap().param("id"),
        Some("А")
    );
    assert_eq!(
        recognize(&routes, "/orders/42/report/")
            .unwrap()
            .param("rest"),
        Some("42/report")
    );
    assert!(recognize(&routes, "/orders/a%2Fb").is_none());
    assert!(recognize(&routes, "/orders/%2e%2e/").is_none());
}

#[test]
fn app_callback_requires_the_declared_authority_and_unambiguous_query() {
    let links = DeepLinks::new("org.example.rivet", "app", 31).unwrap();
    let callback = links.url("/complete/?state=abc%401&note=a+b").unwrap();
    assert_eq!(callback.path(), "/complete/");
    assert_eq!(callback.query("state").as_deref(), Some("abc@1"));
    assert_eq!(callback.query("note").as_deref(), Some("a b"));
    assert!(
        links
            .url("/complete/?state=a&%73tate=b")
            .unwrap()
            .query("state")
            .is_none()
    );
    assert!(
        links
            .parse("org.example.rivet://another/complete/")
            .is_none()
    );
    assert!(links.url("/complete/?state=%00").is_none());
    assert!(DeepLinks::new("javascript", "app", 1).is_err());
    let hostless = DeepLinks::new("org.example.rivet", "", 31).unwrap();
    assert_eq!(
        hostless.url("/complete/?state=default").unwrap().as_str(),
        "org.example.rivet:/complete/?state=default"
    );
    assert!(
        hostless
            .parse("org.example.rivet://another/complete/")
            .is_none()
    );
}

fn pointer(id: u32, phase: PointerPhase, x: f32, y: f32, at: u64) -> PointerEvent {
    PointerEvent::new(id, phase, Point::new(x, y), at)
}

#[test]
fn constrained_pan_can_fail_and_a_right_fling_uses_velocity() {
    let config = GestureConfig {
        pan_distance: 12.0,
        pan_activation_x: Some(GestureRange::new(-12.0, 12.0)),
        pan_failure_y: Some(GestureRange::new(-10.0, 10.0)),
        fling_direction: FlingDirection::Right,
        fling_velocity: 450.0,
        composition: GestureComposition::Simultaneous,
        ..GestureConfig::default()
    };
    let mut detector = GestureDetector::configured(Gesture::PAN | Gesture::FLING, config);
    detector.pointer(pointer(1, PointerPhase::Down, 0.0, 0.0, 0), true);
    assert!(
        detector
            .pointer(pointer(1, PointerPhase::Move, 5.0, 18.0, 20), true)
            .is_empty()
    );
    assert!(
        detector
            .pointer(pointer(1, PointerPhase::Move, 80.0, 18.0, 40), true)
            .is_empty()
    );
    assert!(
        detector
            .pointer(pointer(1, PointerPhase::Up, 80.0, 18.0, 41), true)
            .is_empty()
    );

    detector.pointer(pointer(1, PointerPhase::Down, 0.0, 0.0, 50), true);
    let pan = detector.pointer(pointer(1, PointerPhase::Move, 35.0, 2.0, 70), true);
    assert_eq!(pan[0].phase, GesturePhase::Began);
    let end = detector.pointer(pointer(1, PointerPhase::Up, 37.0, 2.0, 72), true);
    assert_eq!(end[0].phase, GesturePhase::Ended);
    assert_eq!(end[1].gesture, Gesture::FLING);
}

#[test]
fn double_tap_defers_single_even_when_the_second_release_crosses_the_interval() {
    let mut detector = GestureDetector::configured(
        Gesture::TAP | Gesture::DOUBLE_TAP,
        GestureConfig {
            tap_interval_ms: 90,
            ..GestureConfig::default()
        },
    );
    detector.pointer(pointer(1, PointerPhase::Down, 2.0, 4.0, 0), true);
    assert!(
        detector
            .pointer(pointer(1, PointerPhase::Up, 2.0, 4.0, 15), true)
            .is_empty()
    );
    assert!(detector.tick(85, true).is_none());
    detector.pointer(pointer(1, PointerPhase::Down, 2.0, 4.0, 95), true);
    assert!(detector.tick(118, true).is_none());
    let double = detector.pointer(pointer(1, PointerPhase::Up, 2.0, 4.0, 130), true);
    assert_eq!(double.len(), 1);
    assert_eq!(double[0].gesture, Gesture::DOUBLE_TAP);

    detector.pointer(pointer(1, PointerPhase::Down, 2.0, 4.0, 200), true);
    detector.pointer(pointer(1, PointerPhase::Up, 2.0, 4.0, 210), true);
    assert_eq!(detector.tick(301, true).unwrap().gesture, Gesture::TAP);
}

#[test]
fn pinch_and_rotation_emit_independent_phases_on_the_same_stroke() {
    let mut detector = GestureDetector::configured(
        Gesture::PINCH | Gesture::ROTATION,
        GestureConfig {
            composition: GestureComposition::Simultaneous,
            ..GestureConfig::default()
        },
    );
    detector.pointer(pointer(1, PointerPhase::Down, 0.0, 0.0, 0), true);
    let began = detector.pointer(pointer(2, PointerPhase::Down, 10.0, 0.0, 1), true);
    assert_eq!(began.len(), 2);
    let moved = detector.pointer(pointer(2, PointerPhase::Move, 0.0, 20.0, 11), true);
    assert_eq!(moved[0].gesture, Gesture::PINCH);
    assert!((moved[0].scale - 2.0).abs() < 0.01);
    assert_eq!(moved[1].gesture, Gesture::ROTATION);
    assert!((moved[1].rotation - core::f32::consts::FRAC_PI_2).abs() < 0.01);
    let end = detector.pointer(pointer(1, PointerPhase::Up, 0.0, 0.0, 14), true);
    assert_eq!(end.len(), 2);
    assert!(
        end.iter()
            .all(|gesture| gesture.phase == GesturePhase::Ended)
    );
}
