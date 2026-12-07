use std::sync::{Arc, Mutex};

use ffcrate::{
    Action, ActionKind, ButtonVariant, Model, Node, Scene, View, WindowCommand, WindowSpec,
    desktop::Application,
    local_auth::{self, Policy, Request},
    view,
};

const VERIFY: u64 = 1;
const LOCK: u64 = 2;
const ANSWER: u64 = 3;
const ACCESS: &str = "access";

type Pending = Arc<Mutex<Option<Request>>>;

struct Workspace(Pending);

impl Scene for Workspace {
    fn view(&self, model: &Model, _: &View) -> Node {
        let access = model.get(ACCESS);
        let content = match access {
            "open" => view! {
                <View gap={10.0}>
                    <Text text="Your local workspace is open." />
                    <Button key={LOCK} action={LOCK} label="Lock notes" />
                </View>
            },
            "waiting" => view! { <Text text="Waiting for device verification…" /> },
            _ => view! {
                <View gap={10.0}>
                    <Text text={if access.is_empty() { "The workspace is locked." } else { access }} wrap={true} />
                    <Button key={VERIFY} action={VERIFY} label="Verify on this device" variant={ButtonVariant::Primary} />
                </View>
            },
        };
        view! { <View padding={18.0} gap={12.0}><Heading level={1} text="Field Notes" />{content}</View> }
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        match (action.kind, action.id) {
            (ActionKind::Press, VERIFY) if !matches!(model.get(ACCESS), "waiting" | "open") => {
                self.verify(model, commands);
            }
            (ActionKind::Press, LOCK) => model.set(ACCESS, ""),
            (ActionKind::TaskSucceeded, ANSWER) => model.set(ACCESS, "open"),
            (ActionKind::TaskFailed, ANSWER) => model.set(ACCESS, &action.value),
            _ => {}
        }
    }
}

// docs:device-verification
impl Workspace {
    fn verify(&self, model: &mut Model, commands: &mut Vec<WindowCommand>) {
        // The native prompt must be started by the UI thread.
        match local_auth::authenticate("Open your Field Notes workspace", Policy::DeviceOwner) {
            Ok(request) => {
                *self.0.lock().unwrap() = Some(request);
                model.set(ACCESS, "waiting");
                commands.push(WindowCommand::RunTask(ANSWER));
            }
            Err(error) => model.set(ACCESS, error.to_string()),
        }
    }
}

fn main() -> Result<(), String> {
    let pending = Pending::default();
    Application::new(Workspace(pending.clone()))
        .task(ANSWER, move || {
            let request = pending
                .lock()
                .unwrap()
                .take()
                .ok_or("Verification did not start")?;
            request.wait().map_err(|error| error.to_string())?;
            Ok(String::new())
        })
        .run(WindowSpec::new(
            "Field Notes · Device access",
            "/",
            430,
            225,
        ))
}
// docs:end
