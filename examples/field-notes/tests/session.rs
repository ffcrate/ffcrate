use ffcrate::{
    AccessibilityAction, AccessibleRole, Model, Size, WindowCommand,
    system::{Operation, Reply, Request, wire},
};
use ffcrate_field_notes::{FieldLesson, FieldNotes};
use ffcrate_testkit::Harness;
use ffcrate_transfer::{Progress, State};

fn sample(lesson: FieldLesson) -> Harness<FieldNotes> {
    Harness::new(
        FieldNotes(lesson),
        Model::default(),
        "/",
        Size::new(390.0, 435.0),
    )
}

fn activate(app: &mut Harness<FieldNotes>, name: &str) {
    let id = app.find(AccessibleRole::Button, name).unwrap().id;
    app.accessible(id, AccessibilityAction::Activate).unwrap();
}

fn command(app: &mut Harness<FieldNotes>, operation: Operation) -> Request {
    let [WindowCommand::System(request)] = &app.take_commands()[..] else {
        panic!("one {operation:?} command expected");
    };
    assert_eq!(operation, request.operation());
    request.clone()
}

#[test]
fn session_restores_only_after_the_host_returns_the_stored_file() {
    let mut app = sample(FieldLesson::Session);
    let field = app
        .find(AccessibleRole::TextArea, "Crossing notes")
        .unwrap()
        .id;
    app.accessible(
        field,
        AccessibilityAction::SetValue("Check the east gate".into()),
    )
    .unwrap();
    activate(&mut app, "Save draft");
    let save = command(&mut app, Operation::BrowserFile);
    assert_eq!(save.fields()[0], "write");
    assert_eq!(
        wire::unhex(&save.fields()[2]).as_deref(),
        Some(b"Check the east gate".as_slice())
    );
    app.reply(save.action, Reply::ready(vec![]));

    app.relaunch(Model::default(), "/");
    assert!(
        app.find(AccessibleRole::TextArea, "Crossing notes")
            .unwrap()
            .value
            .is_empty()
    );
    activate(&mut app, "Restore draft");
    let load = command(&mut app, Operation::BrowserFile);
    assert_eq!(&load.fields()[..2], ["read", "ffcrate-course-draft-v1.txt"]);
    app.reply(load.action, Reply::ready(vec![save.fields()[2].clone()]));
    assert_eq!(
        app.find(AccessibleRole::TextArea, "Crossing notes")
            .unwrap()
            .value,
        "Check the east gate"
    );
}

#[test]
fn network_view_reads_only_a_completed_download() {
    let mut app = sample(FieldLesson::Network);
    activate(&mut app, "Fetch field brief");
    let queued = command(&mut app, Operation::Transfer);
    assert_eq!(queued.fields()[1], "enqueue");
    let mut download = Progress {
        id: 1,
        state: State::Queued,
        received: 0,
        total: None,
        locator: None,
        error: None,
    };
    app.reply(queued.action, download.reply());
    let advance = command(&mut app, Operation::Transfer);
    assert_eq!(advance.fields()[1], "advance");
    download.state = State::Complete;
    download.locator = Some("blob:http://localhost/brief".into());
    app.reply(advance.action, download.reply());
    let read = command(&mut app, Operation::BrowserBlob);
    let text = "Meet at the east gate.".as_bytes();
    app.reply(
        read.action,
        Reply::ready(vec![
            text.len().to_string(),
            "text/plain".into(),
            wire::hex(text),
        ]),
    );
    assert!(app.snapshot().text().contains("Meet at the east gate."));
}
