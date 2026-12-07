#![cfg(feature = "web")]

use ffcrate::{
    Action, ActionKind, Model, Node, Scene, View, WindowCommand, file_routes, routing, web::Session,
};
use std::cell::{Cell, RefCell};

thread_local! {
    static ROOT_BUILDS: Cell<u64> = const { Cell::new(0) };
    static ROOT_ACTION: Cell<u64> = const { Cell::new(0) };
    static TEAM_BUILDS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

file_routes!("tests/fixtures/file-layouts", PAGES, &'static str);

struct App;

impl Scene for App {
    fn view(&self, model: &Model, view: &View) -> Node {
        let matched = routing::recognize(PAGES, &view.route).unwrap();
        let child = matched.param("tab").unwrap_or(matched.route.page);
        matched.render_layouts(model, view, Node::label().text(child))
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        routing::recognize(PAGES, &action.route)
            .unwrap()
            .dispatch_layouts(model, action, commands);
    }
}

#[test]
fn nested_layouts_follow_the_file_branch_and_keep_their_dom_and_state() {
    let initial = "/teams/offset/";
    let matched = routing::recognize(PAGES, initial).unwrap();
    assert_eq!(
        matched
            .route
            .layouts()
            .iter()
            .map(|layout| layout.pattern)
            .collect::<Vec<_>>(),
        ["/", "/teams/:team/"],
    );
    assert!(routing::recognize(PAGES, "/_layout/").is_none());
    assert!(PAGES.iter().all(|route| !route.pattern.contains("_layout")));
    assert_eq!(
        routing::recognize(PAGES, "/about/")
            .unwrap()
            .route
            .layouts()
            .len(),
        1
    );

    let mut session = Session::new(
        App,
        Model::default(),
        View {
            window: 9,
            route: initial.into(),
        },
    );
    let html = session.render();
    session.commit();
    assert!(html.contains("Team offset") && html.contains("Root draft"));
    assert_eq!(ROOT_BUILDS.get(), 1);
    TEAM_BUILDS.with_borrow(|builds| assert_eq!(builds, &["offset"]));

    // An action handled by the page must not evaluate the layout's function.
    session.event(ActionKind::Press, 3, 3, String::new());
    assert_eq!(ROOT_BUILDS.get(), 1);
    TEAM_BUILDS.with_borrow(|builds| assert_eq!(builds, &["offset"]));

    let edit = ROOT_ACTION.get();
    session.event(ActionKind::Change, edit, edit, "Line 03".into());
    assert!(session.render().contains("Line 03"));
    session.commit();
    let root_evaluations = ROOT_BUILDS.get();

    session.navigate("/teams/offset/activity/");
    let patch = session.render();
    session.commit();
    assert!(patch.contains("activity"));
    assert!(!patch.contains("Root draft") && !patch.contains("Team offset"));
    assert_eq!(ROOT_BUILDS.get(), root_evaluations);
    TEAM_BUILDS.with_borrow(|builds| assert_eq!(builds, &["offset"]));

    session.navigate("/teams/gravure/activity/");
    assert!(session.render().contains("Team gravure"));
    session.commit();
    assert_eq!(ROOT_BUILDS.get(), root_evaluations);
    TEAM_BUILDS.with_borrow(|builds| assert_eq!(builds, &["offset", "gravure"]));
}
