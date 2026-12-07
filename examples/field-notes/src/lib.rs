use ffcrate::{
    Action, ActionKind, ButtonVariant, Color, Model, Node, Scene, Theme, View, WindowCommand,
    system::{BrowserFile, Reply, Request, Status},
    view,
};
use ffcrate_blob::BrowserBlob;
use ffcrate_transfer::{Client, Control, Download, Progress, State};

const FETCH: u64 = 701;
const EDIT: u64 = 702;
const SAVE: u64 = 703;
const RESTORE: u64 = 704;
const CLEAR: u64 = 705;
const PIN: u64 = 706;
const UNLOCK: u64 = 707;
const LOCK: u64 = 708;
const QUEUED: u64 = 711;
const ADVANCED: u64 = 712;
const BRIEF_READ: u64 = 713;
const DRAFT_WRITTEN: u64 = 714;
const DRAFT_READ: u64 = 715;
const DRAFT_REMOVED: u64 = 716;
const BRIEF_ID: u64 = 1;
const BRIEF_LIMIT: usize = 4096;
const DRAFT_LIMIT: usize = 1024;
const BRIEF_SHA256: [u8; 32] = [
    0xc5, 0xf7, 0xa1, 0xaa, 0x80, 0x17, 0x39, 0x5c, 0x9c, 0x8a, 0xf1, 0x60, 0xd0, 0xfa, 0x84, 0x36,
    0x05, 0x64, 0xb6, 0x04, 0xb7, 0x97, 0x70, 0xa4, 0x24, 0xe5, 0xf0, 0xc6, 0x71, 0x7f, 0x73, 0x81,
];

const SHELL: Color = Color::hex(0xeee9dd);
const CARD: Color = Color::hex(0xfffcf4);
const INK: Color = Color::hex(0x233d34);
const OCEAN: Color = Color::hex(0x164637);
const MUTED: Color = Color::hex(0x5d6860);
const LINE: Color = Color::hex(0xc8cebf);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FieldLesson {
    Network,
    Session,
    Authorization,
}

impl FieldLesson {
    pub fn from_slug(slug: &str) -> Option<Self> {
        Some(match slug {
            "network-request" => Self::Network,
            "session-files" => Self::Session,
            "local-access" => Self::Authorization,
            _ => return None,
        })
    }
}

pub struct FieldNotes(pub FieldLesson);

fn key(window: u64, name: &str) -> String {
    format!("field-notes:{window}:{name}")
}

fn read<'a>(model: &'a Model, window: u64, name: &str) -> &'a str {
    model.get(&key(window, name))
}

fn set(model: &mut Model, window: u64, name: &str, value: impl Into<String>) {
    model.set(key(window, name), value);
}

fn send(commands: &mut Vec<WindowCommand>, request: Request) {
    commands.push(WindowCommand::System(request));
}

// docs:download
fn start_download() -> Request {
    let download = Download::new(
        BRIEF_ID,
        "/assets/field-notes/field-brief.txt",
        "field-brief.txt",
        BRIEF_SHA256,
        BRIEF_LIMIT as u64,
    )
    .expect("valid course download");
    queue().enqueue(QUEUED, &download)
}

fn queue() -> Client {
    Client::new("ffcrate-field-brief-v1").expect("valid course namespace")
}

fn next_download(reply: &Reply) -> Option<Request> {
    let progress = Progress::from_reply(reply)?;
    match progress.state {
        State::Queued => Some(queue().control(ADVANCED, BRIEF_ID, Control::Advance)),
        State::Complete => BrowserBlob::read(BRIEF_READ, &progress.locator?, 0, BRIEF_LIMIT),
        _ => None,
    }
}
// docs:end

// docs:session-file
fn session_file(lesson: FieldLesson) -> BrowserFile {
    let name = match lesson {
        FieldLesson::Authorization => "ffcrate-course-private-draft-v1.txt",
        _ => "ffcrate-course-draft-v1.txt",
    };
    BrowserFile::new(name).expect("a plain file name")
}

fn saved_draft(lesson: FieldLesson, action: u64, draft: &str) -> Option<Request> {
    let file = session_file(lesson);
    match action {
        SAVE => file.write(DRAFT_WRITTEN, draft.as_bytes()),
        RESTORE => Some(file.read(DRAFT_READ)),
        CLEAR => Some(file.delete(DRAFT_REMOVED)),
        _ => None,
    }
}
// docs:end

// docs:local-access
fn unlock_demo(model: &mut Model, window: u64) {
    let allowed = read(model, window, "pin") == "2048";
    set(model, window, "pin", "");
    set(model, window, "unlocked", if allowed { "yes" } else { "" });
    set(
        model,
        window,
        "message",
        if allowed {
            "Locker opened."
        } else {
            "That code did not match."
        },
    );
}

fn lock(model: &mut Model, window: u64) {
    for field in ["pin", "unlocked", "draft", "message"] {
        set(model, window, field, "");
    }
}
// docs:end

impl Scene for FieldNotes {
    fn view(&self, model: &Model, view: &View) -> Node {
        let window = view.window;
        let busy = read(model, window, "busy") == "yes";
        let content = match self.0 {
            FieldLesson::Network => network(model, window, busy),
            FieldLesson::Authorization if read(model, window, "unlocked") != "yes" => {
                locker(model, window)
            }
            lesson => session(model, window, busy, lesson == FieldLesson::Authorization),
        };
        let message = (!read(model, window, "message").is_empty()).then(|| {
            view! { <Text text={read(model, window, "message")} color={INK} font_size={13.0} wrap={true} /> }
        });
        view! {
            <ScrollView flex={1.0} theme={Theme::Light} background={SHELL} padding={16.0} gap={12.0}>
                <View background={OCEAN} radius={14.0} padding={16.0} gap={3.0}>
                    <Text text="NORTH PIER" color={Color::hex(0xbde2c2)} bold={true} font_size={11.0} />
                    <Heading level={1} text="Field Notes" color={CARD} font_size={28.0} bold={true} />
                </View>
                {content}
                {message}
            </ScrollView>
        }
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        let window = action.window;
        if let Some(reply) = action.system_reply() {
            self.result(model, window, action.id, &reply, commands);
            return;
        }
        if self.0 == FieldLesson::Authorization && read(model, window, "unlocked") != "yes" {
            match (action.kind, action.id) {
                (ActionKind::Change, PIN) => set(model, window, "pin", &action.value),
                (ActionKind::Press, UNLOCK) | (ActionKind::Submit, PIN) => {
                    unlock_demo(model, window)
                }
                _ => {}
            }
            return;
        }
        if self.0 != FieldLesson::Network
            && (action.kind, action.id) == (ActionKind::Change, EDIT)
            && read(model, window, "busy") != "yes"
        {
            if action.value.len() <= DRAFT_LIMIT {
                set(model, window, "draft", &action.value);
            } else {
                set(
                    model,
                    window,
                    "message",
                    "The draft is limited to 1024 UTF-8 bytes.",
                );
            }
            return;
        }
        if action.kind != ActionKind::Press || read(model, window, "busy") == "yes" {
            return;
        }
        let request = match (self.0, action.id) {
            (FieldLesson::Network, FETCH) => Some(start_download()),
            (FieldLesson::Network, _) => None,
            (FieldLesson::Authorization, LOCK) => {
                lock(model, window);
                None
            }
            (lesson, id) => saved_draft(lesson, id, read(model, window, "draft")),
        };
        if let Some(request) = request {
            set(model, window, "busy", "yes");
            set(model, window, "message", "");
            send(commands, request);
        }
    }
}

impl FieldNotes {
    fn result(
        &self,
        model: &mut Model,
        window: u64,
        action: u64,
        reply: &Reply,
        commands: &mut Vec<WindowCommand>,
    ) {
        if read(model, window, "busy") != "yes" {
            return;
        }
        let message = match (self.0, action) {
            (FieldLesson::Network, QUEUED | ADVANCED) => {
                if let Some(next) = next_download(reply) {
                    send(commands, next);
                    return;
                }
                "The brief could not be downloaded."
            }
            (FieldLesson::Network, BRIEF_READ) => {
                if let Some((length, blob)) = BrowserBlob::chunk(reply)
                    && length == blob.len()
                    && let Ok(text) = std::str::from_utf8(blob.as_bytes())
                {
                    set(model, window, "brief", text);
                    "Brief verified and saved."
                } else {
                    "The saved brief could not be read."
                }
            }
            (FieldLesson::Network, _) => return,
            (_, DRAFT_WRITTEN) if reply.status == Status::Ready => "Draft saved to this browser.",
            (_, DRAFT_READ) => {
                if let Some(bytes) = BrowserFile::read_from_reply(reply)
                    && bytes.len() <= DRAFT_LIMIT
                    && let Ok(draft) = String::from_utf8(bytes)
                {
                    set(model, window, "draft", draft);
                    "Saved draft restored."
                } else {
                    "No readable draft. Save one to try again."
                }
            }
            (_, DRAFT_REMOVED) if reply.status == Status::Ready => {
                set(model, window, "draft", "");
                "Saved draft removed."
            }
            (_, DRAFT_WRITTEN | DRAFT_REMOVED) => {
                "The browser did not complete the file operation."
            }
            _ => return,
        };
        set(model, window, "busy", "");
        set(model, window, "message", message);
    }
}

// docs:network-view
fn network(model: &Model, window: u64, busy: bool) -> Node {
    let brief = read(model, window, "brief");
    view! {
        <View padding={14.0} gap={10.0} radius={12.0} background={CARD} border={LINE}>
            <Heading level={2} text="Latest field brief" font_size={20.0} color={INK} bold={true} />
            <Text text={if brief.is_empty() { "Download the brief for the next crossing." } else { brief }}
                wrap={true} font_size={14.0} color={MUTED} />
            <Button key={FETCH} action={FETCH} enabled={!busy} variant={ButtonVariant::Primary}
                label={if busy { "Fetching…" } else { "Fetch field brief" }} />
        </View>
    }
}
// docs:end

// docs:session-view
fn session(model: &Model, window: u64, busy: bool, can_lock: bool) -> Node {
    let lock_button = can_lock
        .then(|| view! { <Button key={LOCK} action={LOCK} label="Lock notes" enabled={!busy} /> });
    let actions = view! {
        <Row class="flex-wrap items-center gap-2">
            <Button key={SAVE} action={SAVE} label="Save draft" variant={ButtonVariant::Primary}
                enabled={!busy && !read(model, window, "draft").is_empty()} />
            <Button key={RESTORE} action={RESTORE} label="Restore draft" enabled={!busy} />
            <Button key={CLEAR} action={CLEAR} label="Remove draft" enabled={!busy} />
            {lock_button}
        </Row>
    };
    view! {
        <View padding={14.0} gap={10.0} radius={12.0} background={CARD} border={LINE}>
            <Heading level={2} text="Session draft" font_size={20.0} color={INK} bold={true} />
            <Field key={EDIT} action={EDIT} label="Crossing notes" multiline={true}
                value={read(model, window, "draft")} placeholder="Note any changes on the route" enabled={!busy} />
            {actions}
        </View>
    }
}
// docs:end

// docs:locker-view
fn locker(model: &Model, window: u64) -> Node {
    view! {
        <View padding={14.0} gap={10.0} radius={12.0} background={CARD} border={LINE}>
            <Heading level={2} text="Notes locker" font_size={20.0} color={INK} bold={true} />
            <Text text="Use the lesson code 2048 to open the demo locker." color={MUTED} wrap={true} />
            <PinInput key={PIN} action={PIN} label="Lesson code" length={4} masked={true}
                value={read(model, window, "pin")} />
            <Button key={UNLOCK} action={UNLOCK} label="Unlock notes" variant={ButtonVariant::Primary} />
        </View>
    }
}
// docs:end

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_matches_the_file_served_with_the_course() {
        let bytes = include_bytes!("../assets/field-brief.txt");
        assert!(bytes.len() <= BRIEF_LIMIT);
        assert_eq!(ffcrate_crypto::sha256(bytes), BRIEF_SHA256);
    }

    #[test]
    fn locking_forgets_the_unlocked_state_and_in_memory_draft() {
        let mut model = Model::default();
        set(&mut model, 1, "pin", "0000");
        unlock_demo(&mut model, 1);
        assert_eq!(read(&model, 1, "unlocked"), "");
        set(&mut model, 1, "pin", "2048");
        unlock_demo(&mut model, 1);
        assert_eq!(read(&model, 1, "unlocked"), "yes");
        assert_eq!(read(&model, 1, "pin"), "");
        set(&mut model, 1, "draft", "Never store the access code");
        lock(&mut model, 1);
        assert_eq!(read(&model, 1, "unlocked"), "");
        assert_eq!(read(&model, 1, "draft"), "");
    }
}
