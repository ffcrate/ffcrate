use ffcrate::{AccessibilityAction, AccessibleRole, Model, Size};
use ffcrate_gallery_scene::{
    MobileGallery,
    catalog::{self, Platform},
    demo_links,
};
use ffcrate_testkit::Harness;

#[test]
fn chat_composer_accepts_input_and_sends_through_accessibility() {
    let order = catalog::listed(Platform::Desktop)
        .iter()
        .position(|route| route.pattern == "/chat-composer/")
        .unwrap();
    let mut model = Model::default();
    model.set("page:1", order.to_string());
    model.set("storybook.platform", "mobile");
    let mut app = Harness::new(MobileGallery, model, "main", Size::new(440.0, 900.0));
    let editor = app.find(AccessibleRole::TextArea, "Message").unwrap().id;
    app.accessible(editor, AccessibilityAction::Focus).unwrap();
    assert_eq!(app.focused(), Some(editor));
    app.text("Received the PDF.");
    let editor = app.find(AccessibleRole::TextArea, "Message").unwrap();
    assert_eq!(&editor.value, "Received the PDF.");
    let send = app.find(AccessibleRole::Button, "Send").unwrap().id;
    app.accessible(send, AccessibilityAction::Activate).unwrap();
    assert_eq!(app.model().get("chat-composer:1:0"), "Received the PDF.");
}

#[test]
fn cold_link_reaches_the_transfers_story_and_frames_can_be_compared() {
    let model = Model::default();
    let mut app = Harness::new(MobileGallery, model, "main", Size::new(600.0, 900.0));
    let old = app.snapshot();
    app.relaunch(Model::default(), "main");
    app.open_link(
        &demo_links(),
        "local.factory.ffcrate.storybook://app/files-and-transfers/",
    )
    .unwrap();
    assert!(
        app.find(AccessibleRole::Button, "Prepare sample PDF")
            .is_ok()
    );
    let new = app.snapshot();
    assert!(new.compare(old.text()).is_err());
    new.compare(new.text()).unwrap();
}
