use ffcrate::{
    Action, ActionKind, Align, Basis, BuiltinIcon, Button, ButtonSize, ButtonVariant, ColorRole,
    DeepLinks, Edges, KeyboardChatScrollView, KeyboardStickyView, Model, Node, Semantic,
    TextAreaGrowth, WindowCommand, component,
    hooks::{Context, ElementRef, ImperativeRef, Scope, StoreSignal},
};
use std::cell::RefCell;

use crate::{
    Field, Positive, Secondary, Surface, Text,
    catalog::{Platform, StoryView},
};

const COUNTER: u64 = 8001;
const FORM: u64 = 8002;
const HOOKS: u64 = 8003;
const COMPOSER: u64 = 8004;
const NAV_NOTE: u64 = 8050;
const OPEN_DETAILS: u64 = 8051;
const BACK_TO_ORDERS: u64 = 8052;
const OPEN_SIGN_IN: u64 = 8053;
const LINK_RECEIVED: u64 = 8054;
pub const LINK_SCHEME: &str = "local.factory.ffcrate.storybook";
pub(crate) const LOCAL_DOCS_URL: &str = "http://127.0.0.1:4392/";

pub fn documentation_url() -> &'static str {
    option_env!("FFCRATE_DOCS_URL")
        .filter(|url| {
            if url.contains(['\\', '"', '<', '>'])
                || url.chars().any(|ch| ch.is_control() || ch.is_whitespace())
            {
                return false;
            }
            if url.starts_with('/') {
                return !url.starts_with("//");
            }
            let Some((scheme, rest)) = url.split_once("://") else {
                return false;
            };
            let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
            if authority.is_empty() || authority.contains('@') {
                return false;
            }
            scheme == "https"
                || scheme == "http"
                    && ["127.0.0.1", "localhost", "[::1]"].iter().any(|host| {
                        authority == *host
                            || authority
                                .strip_prefix(*host)
                                .and_then(|port| port.strip_prefix(':'))
                                .is_some_and(|port| port.parse::<u16>().is_ok_and(|port| port != 0))
                    })
        })
        .unwrap_or(LOCAL_DOCS_URL)
}

pub fn demo_links() -> DeepLinks {
    DeepLinks::new(LINK_SCHEME, "app", LINK_RECEIVED).expect("valid storybook scheme")
}

pub(crate) fn counter_story(cx: &StoryView<'_>) -> Vec<Node> {
    vec![Scope::render(cx.model, cx.view, COUNTER, CounterView)]
}

pub(crate) fn form_story(cx: &StoryView<'_>) -> Vec<Node> {
    let mut content = vec![Scope::render(cx.model, cx.view, FORM, form)];
    content.extend(crate::forms(cx.model, cx.view));
    content
}

pub(crate) fn composer_story(cx: &StoryView<'_>) -> Vec<Node> {
    vec![Scope::render(cx.model, cx.view, COMPOSER, ChatComposer)]
}

pub(crate) fn hooks_story(cx: &StoryView<'_>) -> Vec<Node> {
    vec![Scope::render(cx.model, cx.view, HOOKS, hook_examples)]
}

pub(crate) fn update(
    path: &str,
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    if action.kind == ActionKind::DeepLink && action.id == LINK_RECEIVED {
        let destination = demo_links().parse(&action.value).and_then(|link| {
            let path = match link.path() {
                "/connected/" if link.query("demo").as_deref() == Some("factory") => {
                    model.set("browser.demo", "Browser callback received");
                    "/deep-links/"
                }
                "/system-services/" => "/system-services/",
                "/files-and-transfers/" => {
                    if link.query("shared").as_deref() == Some("1") {
                        crate::transfer_demo::read_share(commands);
                    }
                    "/files-and-transfers/"
                }
                #[cfg(debug_assertions)]
                path if crate::catalog::find(path, Platform::Desktop)
                    .is_some_and(|matched| matched.route.page.listed) =>
                {
                    path
                }
                _ => return None,
            };
            Some(path.to_owned())
        });
        if let Some(destination) = destination {
            if let Some(index) = crate::catalog::listed(Platform::Desktop)
                .iter()
                .position(|route| route.pattern == destination)
            {
                model.set(crate::page_key(action.window), index.to_string());
                crate::mobile_gallery::close_workbench(model, action.window);
            }
        }
        return true;
    }
    match path {
        #[cfg(debug_assertions)]
        "/diagnostics/" => crate::diagnostics_demo::update(model, action, commands),
        "/counter/" => Scope::dispatch(model, action, commands, COUNTER, CounterView),
        "/form/" => Scope::dispatch(model, action, commands, FORM, form),
        "/chat-composer/" => Scope::dispatch(model, action, commands, COMPOSER, ChatComposer),
        "/hooks/" => Scope::dispatch(model, action, commands, HOOKS, hook_examples),
        "/files-and-transfers/" => crate::transfer_demo::update(model, action, commands),
        "/speech/" => crate::speech_demo::update(model, action, commands),
        "/live-transcription/" => crate::live_transcription_demo::update(model, action, commands),
        "/graphics-surfaces/" => {
            crate::demos::content::graphics_demo::update(model, action, commands)
        }
        "/deep-links/" if action.id == OPEN_SIGN_IN && action.kind == ActionKind::Press => {
            let base = model.get("browser.preview");
            let base = if base.is_empty() {
                "http://127.0.0.1:4387"
            } else {
                base.trim_end_matches('/')
            };
            commands.push(WindowCommand::OpenBrowser(format!("{base}/connect/")));
            true
        }
        _ if path.starts_with("/navigation/") => {
            let window = action.window;
            match (action.id, action.kind) {
                (NAV_NOTE, ActionKind::Change) => model.set(nav_key(window, "note"), &action.value),
                (OPEN_DETAILS, ActionKind::Press) => model.set(nav_key(window, "details"), "yes"),
                (BACK_TO_ORDERS, ActionKind::Press) => model.set(nav_key(window, "details"), ""),
                _ => return false,
            }
            true
        }
        _ => false,
    }
}

#[component]
#[allow(non_snake_case)]
fn CounterView(cx: &mut Scope<'_>) -> Node {
    let arg = |name| crate::components::example_parameter(cx.model(), cx.window(), "counter", name);
    let start = arg("initial-count").parse::<i64>().unwrap_or(0);
    let step = arg("step").parse::<i64>().unwrap_or(1);
    let token = format!(
        "{start}:{}",
        crate::components::revision(cx.model(), cx.window(), "counter")
    );
    let count = use_state(|| 0_i64);
    let baseline = use_state(|| String::from("0:0"));
    let current = if *baseline.get() == token {
        *count.get()
    } else {
        start
    };
    let next = use_memo((current, step), || {
        format!("Next count · {}", current.saturating_add(step))
    });
    cx.use_debug_value("memoized preview", || next.as_str().into());
    let increment = on_press(|event| {
        baseline.set(event, token.clone());
        count.set(event, current.saturating_add(step));
    });
    let decrement = on_press(|event| {
        baseline.set(event, token.clone());
        count.set(event, current.saturating_sub(step));
    });
    let reset = on_press(|event| {
        baseline.set(event, token.clone());
        count.set(event, start);
    });
    panel()
        .child(caption("CURRENT COUNT"))
        .child(
            Node::label()
                .semantic(Semantic::Status)
                .text(current.to_string())
                .font_size(60.0)
                .bold(true)
                .color_role(Text),
        )
        .child(caption(next.as_str()))
        .child(
            Node::row().gap(8.0).children([
                Button::icon(decrement, decrement, "Decrement", BuiltinIcon::Minus)
                    .size(ButtonSize::L)
                    .into(),
                Button::icon(increment, increment, "Increment", BuiltinIcon::Plus)
                    .size(ButtonSize::L)
                    .variant(ButtonVariant::Primary)
                    .into(),
                control("Reset count", reset, false),
            ]),
        )
}

struct TitleEditor {
    input: ElementRef,
}

impl TitleEditor {
    fn select(&self, commands: &mut Vec<WindowCommand>) {
        self.input.select_all(commands);
    }
}

#[component]
fn title_editor(cx: &mut Scope<'_>, parent: &ImperativeRef<TitleEditor>) -> Node {
    let input = use_element_ref();
    use_imperative_handle(parent, input.key(), move || {
        TitleEditor { input }
    });
    let title = on(ActionKind::Change, |event| {
        event.model.set("draft.title", &event.action.value)
    });
    let read_only =
        crate::components::example_parameter(cx.model(), cx.window(), "handoff-form", "readonly")
            == "on";
    let mut editor = Node::input()
        .reference(input)
        .action(title)
        .text(cx.model().get("draft.title"))
        .placeholder("e.g. Project Atlas brief")
        .read_only(read_only);
    if cx.model().get("draft.message").starts_with("Enter") {
        editor = editor.border_role(ColorRole::Danger);
    }
    field("Title", editor)
}

pub(crate) fn form_scenario(model: &mut Model, value: &str) {
    let (title, note, message) = match value {
        "filled" => ("Project brief", "The first draft is ready for review.", ""),
        "invalid" => (
            "",
            "Please check the attached outline.",
            "Enter a title for this handoff.",
        ),
        _ => ("", "", ""),
    };
    model.set("draft.title", title);
    model.set("draft.note", note);
    model.set("draft.message", message);
}

#[component]
fn form(cx: &mut Scope<'_>) -> Node {
    let read_only =
        crate::components::example_parameter(cx.model(), cx.window(), "handoff-form", "readonly")
            == "on";
    let editor = use_imperative_ref::<TitleEditor>();
    let focus = on_press(|event| {
        if let Some(handle) = editor.current() {
            handle.select(event.commands);
        }
    });
    let revision = use_state(|| 0_u32);
    let save = |event: &mut ffcrate::hooks::HookEvent<'_>| {
        if read_only {
            return;
        }
        if event.model.get("draft.title").trim().is_empty() {
            event
                .model
                .set("draft.message", "Enter a title for this handoff.");
            if let Some(handle) = editor.current() {
                handle.input.focus(event.commands);
            }
        } else {
            let next = revision.get().saturating_add(1);
            revision.set(event, next);
            event
                .model
                .set("draft.message", format!("Handoff ready · revision {next}"));
        }
    };
    // Both ways of submitting the form use the same action ID.
    let submit = cx.on("save", ActionKind::Submit, save);
    cx.on_press("save", save);
    let note = on(ActionKind::Change, |event| {
        event.model.set("draft.note", &event.action.value)
    });
    let title = cx.child("title-editor", |cx| title_editor(cx, &editor));
    use_effect(*revision.get(), |_| None);
    panel().child(
        Node::form()
            .key(cx.action("form"))
            .action(submit)
            .gap(13.0)
            .child(title)
            .child(field(
                "Notes",
                Node::text_area()
                    .key(note)
                    .action(note)
                    .auto_grow(TextAreaGrowth::new(2, 5).max_height(138.0))
                    .padding_xy(12.0, 8.0)
                    .text(cx.model().get("draft.note"))
                    .read_only(read_only)
                    .placeholder("Add context for the reviewer"),
            ))
            .child(
                Node::row().gap(8.0).children([
                    control("Save handoff", submit, true)
                        .semantic(Semantic::Submit)
                        .enabled(!read_only),
                    control("Select title", focus, false),
                ]),
            )
            .child(
                Node::label()
                    .semantic(Semantic::Status)
                    .text(cx.model().get("draft.message"))
                    .color_role(Positive),
            ),
    )
}

#[component]
#[allow(non_snake_case)]
fn ChatComposer(cx: &mut Scope<'_>) -> Node {
    let arg =
        |name| crate::components::example_parameter(cx.model(), cx.window(), "chat-composer", name);
    let scenario = arg("draft").to_owned();
    let lines = arg("lines").parse::<u16>().unwrap_or(5).clamp(2, 8);
    let read_only = arg("readonly") == "on";
    let filled = arg("history") != "empty";
    let token = format!(
        "{}:{scenario}",
        crate::components::revision(cx.model(), cx.window(), "chat-composer")
    );
    let draft = use_state(String::new);
    let baseline = use_state(|| String::from("0:"));
    let sent = use_state(|| 0_u32);
    let current = if *baseline.get() == token {
        draft.get().to_string()
    } else {
        scenario
    };
    let write = cx.on("draft", ActionKind::Change, |event| {
        baseline.set(event, token.clone());
        draft.set(event, event.action.value.clone());
    });
    let sample = cx.on_press("sample", |event| {
        baseline.set(event, token.clone());
        draft.set(event, "Project checklist\nRead the brief\nCollect ideas\nDraft an outline\nAdd references\nShare a first draft\nReview comments\nPublish the final draft".into());
    });
    let send = cx.on_press("send", |event| {
        let message = current.trim();
        if !message.is_empty() && !read_only {
            event
                .model
                .set(chat_message_key(event.action.window, *sent.get()), message);
            sent.set(event, sent.get() + 1);
            baseline.set(event, token.clone());
            draft.set(event, String::new());
        }
    });
    let history = [
        "07:00  The project brief is ready.",
        "07:08  I opened a shared folder.",
        "07:23  The first draft is in the folder.",
        "08:05  Two reviewers left comments.",
        "08:42  I added the missing reference.",
        "09:15  The sample files are in the folder.",
        "10:20  The revised draft is ready.",
        "11:06  The checklist matches the brief.",
        "11:55  The layout is ready for review.",
        "12:30  The preview looks good.",
        "13:12  I archived the older versions.",
        "14:00  The team has the updated plan.",
        "14:35  The final files are ready.",
        "15:00  Please leave feedback in the thread.",
    ];
    let messages = history
        .into_iter()
        .filter(|_| filled)
        .map(|message| chat_message(message, false))
        .chain((0..*sent.get()).map(|index| {
            chat_message(cx.model().get(&chat_message_key(cx.window(), index)), true)
        }));
    let editor = ffcrate::Field::new(write, write, "Message")
        .auto_grow(TextAreaGrowth::new(1, lines).max_height(24.0 * f32::from(lines) + 10.0))
        .padding_edges(Edges {
            top: 8.0,
            right: 15.0,
            bottom: 8.0,
            left: 12.0,
        })
        .value(&current)
        .read_only(read_only)
        .placeholder("Write a message")
        .control()
        .font_size(16.0)
        .flex(1.0);
    let composer = Node::column()
        .gap(8.0)
        .child(Node::row().align(Align::Center).gap(8.0).children([
            control("Load sample", sample, false).enabled(!read_only),
            caption(format!("Up to {lines} lines, then scroll inside")),
        ]))
        .child(Node::row().align(Align::End).gap(8.0).children([
            editor,
            control("Send", send, true).enabled(!read_only && !current.trim().is_empty()),
        ]));
    let chat = KeyboardChatScrollView::new(COMPOSER + 2, messages)
        .gap(6.0)
        .with_composer(KeyboardStickyView::new(composer))
        .flex(1.0)
        .flex_basis(Basis::Pixels(0.0));
    let panel = panel()
        .child(crate::title("Project chat", 18.0))
        .child(chat);
    if crate::mobile_gallery::is_mobile(cx.model()) {
        panel.flex(1.0).flex_basis(Basis::Pixels(0.0))
    } else {
        let height = cx.use_dimensions().map_or(480.0, |dims| {
            (dims.content().height() - 190.0).clamp(360.0, 525.0)
        });
        panel.height(height)
    }
}

fn chat_message_key(window: u64, index: u32) -> String {
    format!("chat-composer:{window}:{index}")
}

fn chat_message(message: &str, sent: bool) -> Node {
    Node::label()
        .text(message)
        .color_role(Text)
        .background_role(if sent {
            ColorRole::Selection
        } else {
            ColorRole::Control
        })
        .radius(8.0)
        .padding(10.0)
        .font_size(14.0)
        .wrap(true)
}

static WORKSPACE: Context<&'static str> =
    Context::new("ffcrate.storybook.workspace", || "Default workspace");

#[derive(Default)]
struct Feed {
    version: u32,
    next: u64,
    subscriptions: Vec<(u64, StoreSignal)>,
}

thread_local! {
    static FEED: RefCell<Feed> = RefCell::default();
}

#[component]
fn workspace_readout(cx: &mut Scope<'_>) -> Node {
    let workspace = use_context(&WORKSPACE);
    let snapshot = use_sync_external_store(
        (),
        |wake| {
            let ticket = FEED.with_borrow_mut(|feed| {
                feed.next += 1;
                feed.subscriptions.push((feed.next, wake));
                feed.next
            });
            Box::new(move || {
                FEED.with_borrow_mut(|feed| feed.subscriptions.retain(|(id, _)| *id != ticket))
            })
        },
        || FEED.with_borrow(|feed| feed.version),
        || 0_u32,
    );
    cx.use_debug_value("provider", || workspace.to_string());
    cx.use_debug_value("external snapshot", || snapshot.to_string());
    Node::column()
        .gap(5.0)
        .child(caption(format!("Nearest provider · {workspace}")))
        .child(
            Node::label()
                .semantic(Semantic::Status)
                .text(format!("Store revision · {snapshot}"))
                .color_role(Positive),
        )
}

#[component]
fn hook_examples(cx: &mut Scope<'_>) -> Node {
    let switched = use_state(|| false);
    let mode = if *switched.get() {
        "Personal"
    } else {
        "Workspace"
    };
    let provider = cx.on_press("switch-provider", |event| {
        switched.update(event, |value| !value)
    });
    let store = cx.on_press("external-update", |_| {
        FEED.with_borrow_mut(|feed| {
            feed.version = feed.version.saturating_add(1);
            for (_, subscriber) in &feed.subscriptions {
                subscriber.notify();
            }
        });
    });
    let main = cx.provide_context(&WORKSPACE, mode, |cx| {
        cx.child("workspace", workspace_readout)
    });
    let nested = cx.provide_context(&WORKSPACE, "Design team", |cx| {
        cx.child("quality", workspace_readout)
    });
    panel()
        .child(main)
        .child(nested)
        .child(Node::row().gap(8.0).children([
            control("Switch workspace", provider, true),
            control("Update external store", store, false),
        ]))
}

fn nav_key(window: u64, field: &str) -> String {
    format!("order:{window}:{field}")
}

pub(crate) fn orders(cx: &StoryView<'_>) -> Vec<Node> {
    if cx.platform != Platform::Web && cx.model.get(&nav_key(cx.view.window, "details")) == "yes" {
        return order_detail(cx);
    }
    let mut content = vec![
        panel()
            .child(
                Node::heading(2)
                    .text("Open orders")
                    .color_role(Text)
                    .font_size(23.0)
                    .bold(true),
            )
            .child(field(
                "Project note",
                Node::input()
                    .key(NAV_NOTE)
                    .action(NAV_NOTE)
                    .text(cx.model.get(&nav_key(cx.view.window, "note")))
                    .placeholder("Add a note before opening the order"),
            ))
            .child(
                Node::row()
                    .align(ffcrate::Align::Center)
                    .gap(8.0)
                    .child(
                        Node::column()
                            .flex(1.0)
                            .child(
                                Node::heading(3)
                                    .text("Design review")
                                    .color_role(Text)
                                    .font_size(16.0)
                                    .bold(true),
                            )
                            .child(caption("Order 1042 · Quality")),
                    )
                    .child(link(
                        cx,
                        "Open details",
                        "/navigation/1042/",
                        OPEN_DETAILS,
                        BuiltinIcon::ArrowRight,
                    )),
            ),
    ];
    content.extend(crate::navigation_demo::page(cx.model, cx.view));
    content
}

pub(crate) fn order_detail(cx: &StoryView<'_>) -> Vec<Node> {
    let order = cx
        .path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|part| part.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or("1042");
    let note = cx.model.get(&nav_key(cx.view.window, "note"));
    vec![
        panel()
            .child(caption(format!("ORDER {order}")))
            .child(
                Node::heading(2)
                    .text("Design review")
                    .color_role(Text)
                    .font_size(24.0)
                    .bold(true),
            )
            .child(caption("Status · Ready for quality review"))
            .child(
                Node::heading(3)
                    .text("Project note")
                    .color_role(Text)
                    .font_size(16.0)
                    .bold(true),
            )
            .child(caption(if note.is_empty() {
                "No note has been recorded for this order."
            } else {
                note
            }))
            .child(link(
                cx,
                "Back to orders",
                "/navigation/",
                BACK_TO_ORDERS,
                BuiltinIcon::ArrowLeft,
            )),
    ]
}

pub(crate) fn deep_links_story(cx: &StoryView<'_>) -> Vec<Node> {
    vec![panel().child(caption("Open the browser, then choose Return to Storybook. The browser may ask you to open the native app."))
        .child(control("Open demo sign-in", OPEN_SIGN_IN, true))
        .child(Node::label().semantic(Semantic::Status).text(cx.model.get("browser.demo")).color_role(Positive))]
}

pub(crate) fn connect_story() -> Vec<Node> {
    let destination = demo_links()
        .url("/connected/?demo=factory")
        .expect("valid demo callback");
    vec![
        panel()
            .child(caption(
                "This example uses a sample callback. There is no account or credential form.",
            ))
            .child(
                Node::app_link(&destination)
                    .padding(9.0)
                    .radius(7.0)
                    .background_role(ColorRole::Accent)
                    .child(
                        Node::label()
                            .text("Return to Storybook")
                            .color_role(ColorRole::OnAccent)
                            .bold(true),
                    ),
            ),
    ]
}

fn panel() -> Node {
    Node::column()
        .padding(16.0)
        .gap(12.0)
        .background_role(Surface)
        .radius(12.0)
}

fn field(name: &str, input: Node) -> Node {
    Node::column()
        .semantic(Semantic::FieldLabel)
        .gap(6.0)
        .child(
            Node::label()
                .text(name)
                .color_role(Text)
                .font_size(13.0)
                .bold(true),
        )
        .child(input.background_role(Field).color_role(Text).radius(7.0))
}

fn caption(text: impl Into<String>) -> Node {
    Node::label()
        .semantic(Semantic::Paragraph)
        .text(text)
        .color_role(Secondary)
        .font_size(14.0)
        .wrap(true)
}

pub(crate) fn control(text: &str, id: u64, primary: bool) -> Node {
    crate::button(text, id, primary).key(id)
}

fn link(cx: &StoryView<'_>, text: &str, route: &str, id: u64, icon: BuiltinIcon) -> Node {
    let label = Node::label()
        .text(text)
        .color_role(Text)
        .font_size(13.0)
        .bold(true);
    let icon_node = Node::from(icon).color_role(Text);
    Node::link()
        .key(id)
        .action(id)
        .href(cx.href(route))
        .padding_xy(11.0, 7.0)
        .align(Align::Center)
        .gap(6.0)
        .radius(7.0)
        .background_role(Field)
        .children(if icon == BuiltinIcon::ArrowLeft {
            [icon_node, label]
        } else {
            [label, icon_node]
        })
}
