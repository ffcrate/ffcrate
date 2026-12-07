use std::{cell::Cell, rc::Rc};

use ffcrate::{
    Action, GlobalId, Model, Node, Resource, Scene, Services, Suspension, View, WindowCommand,
    hooks::Scope, view,
};

#[test]
fn jsx_suspense_discards_pending_effects_and_wakes_a_retained_view() {
    struct PendingScene {
        result: Resource<u32>,
        builds: Cell<u32>,
        mounts: Rc<Cell<u32>>,
        fallbacks: Cell<u32>,
    }

    impl PendingScene {
        fn loading(&self) -> &'static str {
            self.fallbacks.set(self.fallbacks.get() + 1);
            "Loading"
        }
    }

    impl Scene for PendingScene {
        fn view(&self, model: &Model, view: &View) -> Node {
            Scope::render_retained(model, view, GlobalId::new(102), (), |cx| {
                self.builds.set(self.builds.get() + 1);
                view! {
                    scope = cx;
                    <Suspense fallback={<Text text={self.loading()}/>}>
                        {cx.try_child("content", |child| {
                            let mounts = self.mounts.clone();
                            child.use_effect("mount", (), move |_| {
                                mounts.set(mounts.get() + 1);
                                None
                            });
                            let value = self.result.read()?;
                            Ok(view! { <Text text={value.to_string()}/> })
                        })?}
                    </Suspense>
                }
            })
        }

        fn update(&self, _: &mut Model, _: &Action, _: &mut Vec<WindowCommand>) {}
    }

    let (result, resolve) = Resource::pending();
    let scene = PendingScene {
        result,
        builds: Cell::default(),
        mounts: Rc::default(),
        fallbacks: Cell::default(),
    };
    let model = Model::default();
    let view = View {
        window: 1,
        route: "/loading/".into(),
    };
    let render = || {
        let node = model.render(&scene, &view);
        scene.commit(&model, &view, &mut Vec::new());
        node
    };

    let fallback = render();
    assert_eq!(fallback, render());
    assert_eq!(scene.builds.get(), 1);
    assert_eq!(scene.mounts.get(), 0);
    assert!(!scene.take_invalidation(&model, view.window));
    resolve.complete(42);
    assert!(scene.take_invalidation(&model, view.window));
    assert!(!scene.take_invalidation(&model, view.window));
    assert_ne!(fallback, render());
    assert_eq!(scene.builds.get(), 2);
    assert_eq!(scene.mounts.get(), 1);
    assert_eq!(scene.fallbacks.get(), 1);
}

#[test]
#[cfg(feature = "web")]
fn nested_jsx_suspense_uses_the_nearest_boundary() {
    use ffcrate::{component, hooks::ComponentScene, web::Dom};

    #[component(scope)]
    fn page(scope: &mut Scope<'_>, title: &Resource<&str>, body: &Resource<&str>) -> Node {
        ffcrate::view! {
            <Suspense fallback={<Text text="Loading page"/>}>
                <View>
                    <Text text={*title.read()?}/>
                    <Suspense fallback={<Text text="Loading body"/>}>
                        <Text text={*body.read()?}/>
                    </Suspense>
                </View>
            </Suspense>
        }
    }

    let (title, finish_title) = Resource::pending();
    let (body, finish_body) = Resource::pending();
    let scene = ComponentScene::new(1, |scope: &mut Scope<'_>| page(scope, &title, &body));
    let model = Model::default();
    let view = View {
        window: 1,
        route: "/".into(),
    };
    let render = || Dom::new(&model.render(&scene, &view)).html();

    let html = render();
    assert!(html.contains("Loading page"));
    assert!(!html.contains("Loading body"));
    finish_title.complete("Page title");

    let html = render();
    assert!(html.contains("Page title") && html.contains("Loading body"));
    assert!(!html.contains("Loading page"));
    finish_body.complete("Page body");

    let html = render();
    assert!(html.contains("Page title") && html.contains("Page body"));
    assert!(!html.contains("Loading"));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn manual_suspension_can_be_resumed_by_an_independent_producer() {
    let (pending, resume) = Suspension::pending();
    assert!(pending.check().is_err());
    std::thread::spawn(move || resume.resume()).join().unwrap();
    assert!(pending.check().is_ok());
}

#[test]
fn scoped_services_override_bindings_without_mutating_the_parent() {
    trait Source {
        fn shifts(&self) -> u32;
    }
    struct Fixture(u32);
    impl Source for Fixture {
        fn shifts(&self) -> u32 {
            self.0
        }
    }

    let original: Rc<dyn Source> = Rc::new(Fixture(84));
    let registry = Services::new().with(original.clone());
    let count = registry
        .inject::<dyn Source, _>(|source| source.shifts())
        .unwrap();
    assert_eq!(count, 84);
    assert_eq!(registry.require::<u32>().unwrap_err().type_name, "u32");
    let model = Model::default().with_services(registry.clone());
    let view = View {
        window: 2,
        route: "/services/".into(),
    };
    Scope::render(&model, &view, 9, |cx| {
        assert!(Rc::ptr_eq(
            &cx.use_service::<dyn Source>().unwrap(),
            &original
        ));
        cx.provide_services(
            |scope| scope.insert::<dyn Source>(Rc::new(Fixture(12))),
            |cx| {
                assert_eq!(cx.use_service::<dyn Source>().unwrap().shifts(), 12);
            },
        );
        assert_eq!(cx.use_service::<dyn Source>().unwrap().shifts(), 84);
        Node::view()
    });
    assert!(Rc::ptr_eq(
        &registry.require::<dyn Source>().unwrap(),
        &original
    ));
}
