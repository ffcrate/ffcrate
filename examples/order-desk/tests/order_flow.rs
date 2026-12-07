use ffcrate::{AccessibilityAction, AccessibleRole, Model, Size};
use ffcrate_order_desk::{Lesson, OrderDesk};
use ffcrate_testkit::Harness;

fn press(app: &mut Harness<OrderDesk>, label: &str) {
    let id = app.find(AccessibleRole::Button, label).unwrap().id;
    app.accessible(id, AccessibilityAction::Activate).unwrap();
}

fn fill(app: &mut Harness<OrderDesk>, label: &str, value: &str) {
    let id = app.find(AccessibleRole::TextField, label).unwrap().id;
    app.accessible(id, AccessibilityAction::SetValue(value.into()))
        .unwrap();
}

fn new_app() -> Harness<OrderDesk> {
    checkpoint(Lesson::Forms)
}

fn checkpoint(lesson: Lesson) -> Harness<OrderDesk> {
    Harness::new(
        OrderDesk::new(lesson),
        Model::default(),
        "/",
        Size::new(600.0, 520.0),
    )
}

#[test]
fn each_checkpoint_exposes_the_interaction_it_teaches() {
    let first = checkpoint(Lesson::FirstWindow);
    assert!(first.find(AccessibleRole::Heading, "Order Desk").is_ok());
    assert!(
        first
            .find(AccessibleRole::Text, "#1042 · Paper samples")
            .is_err()
    );

    let list = checkpoint(Lesson::Components);
    assert!(
        list.find(AccessibleRole::Text, "#1042 · Paper samples")
            .is_ok()
    );

    let mut filter = checkpoint(Lesson::Actions);
    press(&mut filter, "Show open orders");
    assert!(filter.find(AccessibleRole::Text, "2 of 3 orders").is_ok());

    let mut search = checkpoint(Lesson::Search);
    fill(&mut search, "Search orders", "paper");
    assert!(search.find(AccessibleRole::Text, "1 of 3 orders").is_ok());

    let mut navigation = checkpoint(Lesson::Navigation);
    press(&mut navigation, "Open 1042");
    assert!(
        navigation
            .find(AccessibleRole::Heading, "Order 1042")
            .is_ok()
    );
    assert!(
        navigation
            .find(AccessibleRole::TextField, "Handoff note")
            .is_err()
    );
}

// docs:navigation-test
#[test]
fn returning_to_the_list_preserves_the_search() {
    let mut app = new_app();
    fill(&mut app, "Search orders", "paper");
    assert!(app.find(AccessibleRole::Button, "Open 1047").is_err());
    press(&mut app, "Open 1042");
    assert!(app.find(AccessibleRole::Heading, "Order 1042").is_ok());
    press(&mut app, "Back to orders");
    let search = app
        .find(AccessibleRole::TextField, "Search orders")
        .unwrap();
    assert_eq!(search.value, "paper");
}
// docs:end

#[test]
fn only_valid_notes_are_saved_per_order() {
    let mut app = new_app();
    press(&mut app, "Open 1042");
    press(&mut app, "Save note");
    assert!(
        app.find(AccessibleRole::Text, "Enter a note before saving")
            .is_ok()
    );
    fill(&mut app, "Handoff note", "  Confirm stock.  ");
    press(&mut app, "Save note");
    assert!(app.find(AccessibleRole::Text, "Note saved").is_ok());
    press(&mut app, "Back to orders");
    press(&mut app, "Open 1047");
    assert!(
        app.find(AccessibleRole::TextField, "Handoff note")
            .unwrap()
            .value
            .is_empty()
    );
    press(&mut app, "Back to orders");
    press(&mut app, "Open 1042");
    assert_eq!(
        app.find(AccessibleRole::TextField, "Handoff note")
            .unwrap()
            .value,
        "Confirm stock."
    );
}
