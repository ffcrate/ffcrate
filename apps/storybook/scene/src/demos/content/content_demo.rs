use std::sync::OnceLock;

use ffcrate::{
    Action, ActionKind, ColorRole, ContextMenu, GlobalId, Layer, MenuItem, MenuPreview,
    MenuReaction, Model, Node, Portal, WindowCommand,
    hooks::{Context, Scope},
    webview::WebView,
};
use ffcrate_html::{Display, Document, RenderContext, Renderer};

use crate::{
    appearance,
    catalog::{Platform, StoryView},
};

const OPEN_LINK: u64 = 0xa860;
const LOAD_REMOTE: u64 = 0xa861;
const WEB_MESSAGE: u64 = 0xa862;
const PREVIEW: u64 = 0xa863;
const COPY: u64 = 0xa864;
const ARCHIVE: u64 = 0xa865;
const REPLY: u64 = 0xa866;
const APPROVE: u64 = 0xa867;
const LOVE: u64 = 0xa868;
const CELEBRATE: u64 = 0xa869;
const PORTAL_SCOPE: u64 = 0xa870;
const PORTAL: GlobalId = GlobalId::new(0xa871);
const REFERENCE: &str = "https://example.com/";
static WORKSPACE: Context<&'static str> = Context::new("content-demo.workspace", || "No workspace");

pub(crate) fn html(cx: &StoryView<'_>) -> Vec<Node> {
    static HTML: OnceLock<Document> = OnceLock::new();
    let width = demo_width(cx);
    let document = HTML.get_or_init(|| Document::parse(r#"
        <style>
            .notice { border-radius: 8px; padding: 12px; margin: 7px 0; }
            .notice strong { color: #326784; }
        </style>
        <h3>Review checklist</h3>
        <p class="notice info"><strong>Layout check</strong> · The draft is ready for review.</p>
        <p>Keep H<sub><strong>2</strong></sub>O and m<sup>2</sup> on the same line. The
           <u>review note</u> replaces a <s>draft</s> and keeps its <a href="/reference">source link</a>.</p>
        <p></p>
        <ol start="0" reversed><li>Check labels<li>Compare card layouts<ul><li>Project Atlas</ul><li>Record the result</ol>
        <table>
            <caption>Layout measurements</caption>
            <tr><th colspan="2">Project Atlas</th><th>Result</th></tr>
            <tr><td rowspan="2"><strong>Preview</strong></td><td>Height</td><td>240 px</td></tr>
            <tr><td>Width</td><td>840 px</td></tr>
        </table>
        <p data-direction="right">The note is aligned by its source document.</p>
        <p>Compare <math-inline>2 \times \pi</math-inline> with yesterday’s result.</p>
        <status-chip>Ready for review</status-chip>
    "#).expect("valid Storybook HTML"));
    let chip = |_: &ffcrate_html::Element, cx: &RenderContext, children: Vec<Node>| {
        Some(
            Node::column()
                .key(cx.key)
                .padding_xy(10.0, 6.0)
                .radius(8.0)
                .background_role(ColorRole::PositiveSoft)
                .children(children),
        )
    };
    let native = Renderer::new(0xa880, width)
        .base_url(REFERENCE)
        .theme(appearance::theme(cx.model))
        .lesson_markup(true)
        .on_link(OPEN_LINK)
        .tag("status-chip", Display::Block, &chip)
        .render(document);
    let preview = WebView::document(r#"<meta name="viewport" content="width=device-width, initial-scale=1">
        <style>body{margin:0;padding:18px;color:#203448;background:#e8eff5;font:15px system-ui}
        input{box-sizing:border-box;width:100%;border:1px solid #93aec0;border-radius:7px;padding:9px}
        article{border-bottom:1px solid #b2c6d5;padding:12px 0}</style>
        <h2>Project notes</h2><label>Draft inside the web surface<input placeholder="Try typing here"></label>
        <article>Draft submitted</article><article>Layout approved</article>
        <article>Accessibility checked</article><article>Share the final version</article>"#).unwrap();
    let mut example = Node::column()
        .gap(10.0)
        .child(
            Node::web_view(0xa882, preview)
                .width(width)
                .height(210.0)
                .accessible_name("Embedded project notes")
                .child(
                    Node::label()
                        .text("This host opens remote web content in the system browser.")
                        .wrap(true),
                ),
        )
        .child(crate::button("Open remote example", LOAD_REMOTE, false));
    if cx.model.get("content.remote") == "open" {
        let remote = WebView::url(REFERENCE)
            .unwrap()
            .scripts(true)
            .on_message(WEB_MESSAGE);
        example = example.child(
            Node::web_view(0xa883, remote)
                .width(width)
                .height(260.0)
                .accessible_name("Remote web example"),
        );
    }
    vec![native, crate::title("Embedded page", 20.0), example]
}

fn demo_width(cx: &StoryView<'_>) -> f32 {
    let available = cx
        .model
        .viewport(cx.view.window)
        .map(|view| view.dimensions.window().width())
        .unwrap_or(match cx.platform {
            Platform::Mobile => 390.0,
            Platform::Desktop => 1100.0,
            Platform::Web => 900.0,
        });
    (available
        - match cx.platform {
            Platform::Desktop => 305.0,
            _ => 52.0,
        })
    .clamp(220.0, 680.0)
}

pub(crate) fn context_menu(cx: &StoryView<'_>) -> Vec<Node> {
    let menu = ContextMenu::new([
        MenuItem::action("Reply", REPLY),
        MenuItem::action("Copy note", COPY),
        MenuItem::separator(),
        MenuItem::submenu(
            "Move",
            [
                MenuItem::action("Archive", ARCHIVE),
                MenuItem::action("Review", APPROVE),
            ],
        ),
    ])
    .preview(MenuPreview::default().reactions([
        MenuReaction::new("👍", "Approve", APPROVE),
        MenuReaction::new("❤️", "Love", LOVE),
        MenuReaction::new("🎉", "Celebrate", CELEBRATE),
    ]));
    let mut card = Node::column()
        .key(PREVIEW)
        .padding(16.0)
        .radius(12.0)
        .gap(9.0)
        .background_role(ColorRole::Sidebar)
        .accessible_name("Project draft")
        .context_menu(menu)
        .child(crate::title("Project draft", 18.0))
        .child(crate::caption("Project Atlas · 14:30"));
    for line in [
        "The new labels arrived at 14:30.",
        "Alex uploaded the first draft.",
        "Quality checked the opening samples.",
        "The material count matched the worksheet.",
        "Two tasks are waiting for review.",
        "The team can open the shared preview.",
        "Send the worksheet after the supervisor signs.",
        "The selected reaction appears below this card.",
    ] {
        card = card.child(Node::label().text(line).wrap(true));
    }
    let result = match cx.model.get("content.menu") {
        "" => "No action selected",
        value => value,
    };
    vec![
        card,
        crate::caption(result),
        Scope::render(cx.model, cx.view, PORTAL_SCOPE, portal_demo),
    ]
}

fn portal_demo(cx: &mut Scope<'_>) -> Node {
    let open = cx.use_state("portal", || false);
    let toggle = cx.on_press("toggle", |event| open.update(event, |value| !value));
    let source = cx
        .provide_context(&WORKSPACE, "Quality workspace", |cx| cx.capture_contexts())
        .only(&[WORKSPACE.key()]);
    let panel = cx
        .provide_context(&WORKSPACE, "Window host", |cx| {
            Portal::with_contexts(cx, PORTAL, &source, |cx| {
                let workspace = cx.use_context(&WORKSPACE);
                let count = cx.use_state("count", || 0_u32);
                let increment =
                    cx.on_press("increment", |event| count.update(event, |value| value + 1));
                Node::column()
                    .padding(15.0)
                    .gap(10.0)
                    .radius(11.0)
                    .border_role(ColorRole::Border)
                    .background_role(ColorRole::Surface)
                    .child(crate::title(*workspace, 16.0))
                    .child(crate::button(
                        &format!("Count {}", count.get()),
                        increment,
                        true,
                    ))
                    .child(crate::button(
                        if *open.get() {
                            "Return inline"
                        } else {
                            "Move to portal"
                        },
                        toggle,
                        false,
                    ))
            })
        })
        .layer(open.get().then(Layer::centered));
    Node::column().gap(10.0).child(panel)
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    if Scope::dispatch(model, action, commands, PORTAL_SCOPE, portal_demo) {
        return true;
    }
    match (action.kind, action.id) {
        (ActionKind::Press, OPEN_LINK)
            if ffcrate::webview::Origin::parse(&action.value).is_ok() =>
        {
            commands.push(WindowCommand::OpenBrowser(action.value.clone()));
        }
        (ActionKind::Press, LOAD_REMOTE) => model.set("content.remote", "open"),
        (ActionKind::WebMessage, WEB_MESSAGE) => model.set("content.web-message", &action.value),
        (ActionKind::MenuSelect, COPY) => {
            commands.push(WindowCommand::CopyText(
                "The new labels arrived at 14:30.".into(),
            ));
            model.set("content.menu", "Note copied");
        }
        (ActionKind::MenuSelect, id @ (REPLY | APPROVE | LOVE | CELEBRATE | ARCHIVE)) => {
            model.set(
                "content.menu",
                match id {
                    REPLY => "Reply selected",
                    ARCHIVE => "Moved to archive",
                    APPROVE => "Approved 👍",
                    LOVE => "Reacted ❤️",
                    _ => "Reacted 🎉",
                },
            );
        }
        _ => return false,
    }
    true
}
