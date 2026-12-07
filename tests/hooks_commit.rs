use std::{cell::RefCell, rc::Rc};

use ffcrate::{
    Model, Node, Scene, View, WindowCommand, component,
    hooks::{ComponentScene, ImperativeRef, Scope},
};

#[test]
fn effects_commit_and_cleanup_while_memo_and_ref_follow_the_mount() {
    let observed = Rc::new(RefCell::new(Vec::new()));
    let trace = observed.clone();
    let mut model = Model::default();
    let scene = ComponentScene::new(7, move |cx: &mut Scope<'_>| {
        let dependency = cx.model().number("source");
        let _cached = cx.use_memo("value", dependency, || {
            trace.borrow_mut().push(format!("memo:{dependency}"));
            dependency.to_string()
        });
        let reference = cx.use_ref("mount", || {
            trace.borrow_mut().push("ref:init".into());
            0
        });
        let child = cx.use_element_ref("child");
        let trace = trace.clone();
        cx.use_effect("setup", dependency, move |commands| {
            *reference.borrow_mut() += 1;
            trace.borrow_mut().push(format!("effect:{dependency}"));
            child.focus(commands);
            Some(Box::new(move || {
                trace.borrow_mut().push(format!("cleanup:{dependency}"))
            }))
        });
        Node::input().reference(child)
    });
    let view = View {
        window: 3,
        route: "/form/".into(),
    };
    let mut commands = Vec::new();

    model.render(&scene, &view);
    model.render(&scene, &view);
    assert_eq!(&*observed.borrow(), &["memo:0", "ref:init"]);
    scene.commit(&model, &view, &mut commands);
    assert!(matches!(
        commands.as_slice(),
        [WindowCommand::FocusWidget { window: 3, .. }]
    ));

    model.render(&scene, &view);
    scene.commit(&model, &view, &mut Vec::new());
    model.set("source", "7");
    model.render(&scene, &view);
    scene.commit(&model, &view, &mut Vec::new());
    scene.unmount(&model, &view);
    assert_eq!(
        &*observed.borrow(),
        &[
            "memo:0",
            "ref:init",
            "effect:0",
            "memo:7",
            "cleanup:0",
            "effect:7",
            "cleanup:7",
        ]
    );

    model.render(&scene, &view);
    assert_eq!(&observed.borrow()[7..], &["memo:7", "ref:init"]);
}

#[test]
fn short_effects_and_handles_have_independent_commit_slots() {
    #[component(scope)]
    fn editor(
        scope: &mut Scope<'_>,
        trace: &Rc<RefCell<Vec<&'static str>>>,
        output: &ImperativeRef<i64>,
    ) -> Node {
        let revision = scope.model().number("revision");
        let mount = trace.clone();
        use_effect((), move |_| {
            mount.borrow_mut().push("mount");
            Some(Box::new(move || mount.borrow_mut().push("unmount")))
        });
        let changes = trace.clone();
        use_effect(revision, move |_| {
            changes.borrow_mut().push("observe");
            Some(Box::new(move || changes.borrow_mut().push("unobserve")))
        });
        let explicit = trace.clone();
        scope.use_effect("named", (), move |_| {
            explicit.borrow_mut().push("named");
            None
        });
        use_imperative_handle(output, revision, move || revision);
        #[cfg(debug_assertions)]
        use_debug_value(|| revision.to_string());
        Node::label().text(revision.to_string())
    }

    let trace = Rc::new(RefCell::new(Vec::new()));
    let output = ImperativeRef::default();
    let scene = ComponentScene::new(8, |scope: &mut Scope<'_>| editor(scope, &trace, &output));
    let mut model = Model::default();
    let view = View {
        window: 3,
        route: "/editor/".into(),
    };

    model.render(&scene, &view);
    scene.commit(&model, &view, &mut Vec::new());
    assert_eq!(&*trace.borrow(), &["mount", "observe", "named"]);
    assert_eq!(output.current().as_deref(), Some(&0));

    model.set("revision", "2");
    model.render(&scene, &view);
    scene.commit(&model, &view, &mut Vec::new());
    assert_eq!(&trace.borrow()[3..], &["unobserve", "observe"]);
    assert_eq!(output.current().as_deref(), Some(&2));

    scene.unmount(&model, &view);
    assert!(trace.borrow()[5..].contains(&"unmount"));
    assert!(trace.borrow()[5..].contains(&"unobserve"));
    assert!(output.current().is_none());
}

#[test]
fn direct_view_for_server_html_never_registers_an_effect() {
    let scene = ComponentScene::new(5, |cx: &mut Scope<'_>| {
        cx.use_effect(
            "server-side",
            (),
            |_| -> Option<ffcrate::hooks::EffectCleanup> {
                panic!("effect must not run during server rendering")
            },
        );
        Node::label().text("server HTML")
    });
    let model = Model::default();
    let view = View {
        window: 4,
        route: "/".into(),
    };
    let _ = scene.view(&model, &view);
    scene.commit(&model, &view, &mut Vec::new());
}

#[test]
fn retained_components_keep_hooks_and_skip_view_evaluation_when_moved() {
    use ffcrate::{Action, GlobalId, Layer, Portal};
    use std::cell::Cell;

    struct TestScene {
        evaluated: Cell<u32>,
        mounted: Rc<Cell<u32>>,
        cleaned: Rc<Cell<u32>>,
    }
    impl Scene for TestScene {
        fn view(&self, model: &Model, view: &View) -> Node {
            if model.get("unmount") == "true" {
                return Node::column();
            }
            let id = GlobalId::new(90);
            let child = Scope::render_retained(model, view, id, (), |cx| {
                self.evaluated.set(self.evaluated.get() + 1);
                let text = cx.model().get("text").to_owned();
                if text != "remove effect" {
                    let mounted = self.mounted.clone();
                    let cleaned = self.cleaned.clone();
                    cx.use_effect("live", (), move |_| {
                        mounted.set(mounted.get() + 1);
                        Some(Box::new(move || cleaned.set(cleaned.get() + 1)))
                    });
                }
                Node::input().text(text)
            });
            let portal = Portal::new(id, child);
            if model.get("floating") == "true" {
                Node::column().child(portal.layer(Layer::centered()))
            } else {
                Node::row().child(portal)
            }
        }

        fn update(&self, _: &mut Model, _: &Action, _: &mut Vec<WindowCommand>) {}
    }

    let mut model = Model::default();
    let scene = TestScene {
        evaluated: Cell::new(0),
        mounted: Rc::default(),
        cleaned: Rc::default(),
    };
    let view = View {
        window: 5,
        route: "/".into(),
    };
    let render = |model: &Model| {
        Model::render(model, &scene, &view);
        scene.commit(model, &view, &mut Vec::new());
    };
    render(&model);
    model.set("floating", "true");
    render(&model);
    model.set("floating", "false");
    render(&model);
    assert_eq!(
        (
            scene.evaluated.get(),
            scene.mounted.get(),
            scene.cleaned.get()
        ),
        (1, 1, 0)
    );
    model.set("text", "remove effect");
    render(&model);
    assert_eq!(
        (
            scene.evaluated.get(),
            scene.mounted.get(),
            scene.cleaned.get()
        ),
        (2, 1, 1)
    );
    model.set("unmount", "true");
    render(&model);
    model.set("unmount", "false");
    render(&model);
    assert_eq!(scene.evaluated.get(), 3);
}

#[cfg(feature = "web")]
#[test]
fn route_slot_patches_the_page_without_rebuilding_its_layout() {
    use ffcrate::{Action, GlobalId, routing::Slot, web::Session};
    use std::cell::Cell;

    struct Catalogue {
        evaluations: Rc<Cell<u8>>,
        mounts: Rc<Cell<u8>>,
    }

    impl Scene for Catalogue {
        fn view(&self, model: &Model, view: &View) -> Node {
            let page = Node::label().key(202).text(view.route.as_str());
            Slot::new(GlobalId::new(200)).render(model, view, (), page, |cx, outlet| {
                self.evaluations.set(self.evaluations.get() + 1);
                let mounts = self.mounts.clone();
                cx.use_effect("layout", (), move |_| {
                    mounts.set(mounts.get() + 1);
                    None
                });
                Node::row()
                    .child(Node::label().key(201).text(cx.model().get("sidebar")))
                    .child(outlet)
            })
        }

        fn update(&self, _: &mut Model, _: &Action, _: &mut Vec<WindowCommand>) {}
    }

    let evaluations = Rc::new(Cell::new(0));
    let mounts = Rc::new(Cell::new(0));
    let mut model = Model::default();
    model.set("sidebar", "persistent menu");
    let mut browser = Session::new(
        Catalogue {
            evaluations: evaluations.clone(),
            mounts: mounts.clone(),
        },
        model,
        View {
            window: 3,
            route: "/reports/".into(),
        },
    );
    let first = browser.render();
    browser.commit();
    assert!(first.contains("persistent menu"));
    browser.navigate("/reports/42/");
    let patch = browser.render();
    browser.commit();
    assert!(patch.contains("/reports/42/"));
    assert!(!patch.contains("persistent menu"));
    assert_eq!((evaluations.get(), mounts.get()), (1, 1));

    browser.model_mut().set("sidebar", "updated menu");
    assert!(browser.render().contains("updated menu"));
    browser.commit();
    assert_eq!((evaluations.get(), mounts.get()), (2, 1));
}

#[test]
fn one_control_id_handles_multiple_kinds_and_ignores_the_rest() {
    use ffcrate::{Action, ActionKind, view};

    #[component]
    fn editor() -> Node {
        let edit = on([ActionKind::Change, ActionKind::Submit], |e| {
            e.model.set("observed", format!("{:?}", e.action.kind));
        });
        view! { <Input action={edit}/> }
    }

    let mut model = Model::default();
    let scene = ComponentScene::new(1, editor);
    let view = View {
        window: 4,
        route: "/".into(),
    };
    let mut key = 0;
    Scope::render(&model, &view, 1, |cx| {
        key = cx.action("edit");
        editor(cx)
    });
    let mut commands = Vec::new();

    for kind in [ActionKind::Change, ActionKind::Submit] {
        let mut action = Action::new(key, key, kind);
        action.window = view.window;
        scene.update(&mut model, &action, &mut commands);
        assert_eq!(model.get("observed"), format!("{kind:?}"));
    }
    let mut action = Action::new(key, key, ActionKind::Press);
    action.window = view.window;
    scene.update(&mut model, &action, &mut commands);
    assert_eq!(model.get("observed"), "Submit");
}
