use ffcrate::{
    Action, ActionKind, Button, ButtonVariant, ColorRole, Dialog, Field, GlobalId, Layer, Model,
    Node, Placement, Popover, Popup, Portal, Semantic, Tooltip, WindowCommand, hooks::Scope,
};

use crate::{card, catalog::StoryView, label};

const MOVE: u64 = 61_010;
const INLINE: u64 = 61_011;
const POPUP: u64 = 61_012;
const POPOVER: u64 = 61_013;
const DIALOG: u64 = 61_014;
const CLOSE: u64 = 61_015;
const TIP: u64 = 61_016;
const NOTE: u64 = 61_017;
const EDITOR: GlobalId = GlobalId::new(61_020);
const PANEL: GlobalId = GlobalId::new(61_021);
const HINT: GlobalId = GlobalId::new(61_022);

fn key(window: u64, name: &str) -> String {
    format!("layers:{window}:{name}")
}

fn action(id: u64, text: &str) -> Node {
    Button::new(id, id, text)
        .variant(ButtonVariant::Secondary)
        .into()
}

fn editor(cx: &mut Scope<'_>) -> Node {
    cx.component_name("Retained draft editor");
    let text = cx.use_state("draft", String::new);
    let count = cx.use_state("count", || 0_i64);
    let change = cx.on("change draft", ActionKind::Change, |event| {
        text.set(event, event.action.value.clone());
    });
    let increment = cx.on_press("increment", |event| count.update(event, |value| value + 1));
    Node::column()
        .width(310.0)
        .padding(13.0)
        .gap(8.0)
        .radius(8.0)
        .background_role(ColorRole::Field)
        .border_role(ColorRole::Border)
        .child(
            Field::new(61_025, change, "Handoff draft")
                .value(text.get())
                .placeholder("Write a note before moving the editor"),
        )
        .child(
            Node::row()
                .gap(8.0)
                .child(Button::new(61_026, increment, "Increment"))
                .child(
                    label(format!("Count {}", count.get()), 13.0, ColorRole::Text)
                        .semantic(Semantic::Status),
                ),
        )
        .child(action(MOVE, "Move editor"))
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let window = cx.view.window;
    let slot = cx.model.number(&key(window, "mount")).clamp(0, 2);
    let open = cx.model.number(&key(window, "open")) as u64;
    let portal = Portal::new(
        EDITOR,
        Scope::render_retained(cx.model, cx.view, EDITOR, (), editor),
    );
    let editor = if slot == 2 {
        portal
            .layer(
                Layer::anchored(INLINE, Placement::Below)
                    .on_dismiss(61_019)
                    .dismiss_on_outside(true),
            )
            .into()
    } else {
        Node::from(portal)
    };
    let mut inline = Node::column()
        .gap(8.0)
        .child(
            label(
                match slot {
                    0 => "Editor · primary slot",
                    1 => "Editor · secondary slot",
                    _ => "Editor · floating layer",
                },
                14.0,
                ColorRole::Text,
            )
            .bold(true),
        )
        .child(action(INLINE, "Cycle editor placement"));
    if slot != 1 {
        inline = inline.child(editor);
    } else {
        inline = inline.child(Node::column().padding_xy(12.0, 0.0).child(editor));
    }

    let launchers = Node::row().gap(8.0).children([
        action(POPUP, "Open popup"),
        action(POPOVER, "Open popover"),
        action(DIALOG, "Open dialog"),
        action(TIP, "Focus for tooltip"),
    ]);
    let close = || action(CLOSE, "Close layer");
    let overlay = match open {
        POPUP => Some(
            Popup::new(
                PANEL,
                POPUP,
                Node::column()
                    .width(200.0)
                    .gap(6.0)
                    .padding(8.0)
                    .radius(7.0)
                    .background_role(ColorRole::Surface)
                    .border_role(ColorRole::Border)
                    .child(action(61_018, "Copy project name"))
                    .child(close()),
            )
            .on_dismiss(CLOSE)
            .into(),
        ),
        POPOVER => Some(
            Popover::new(
                PANEL,
                POPOVER,
                "Project details",
                Node::column()
                    .width(270.0)
                    .gap(9.0)
                    .child(label("Project Atlas · Research", 15.0, ColorRole::Text).bold(true))
                    .child(
                        Field::new(61_027, NOTE, "Review note")
                            .value(cx.model.get(&key(window, "note"))),
                    )
                    .child(close()),
            )
            .on_dismiss(CLOSE)
            .into(),
        ),
        DIALOG => Some(
            Dialog::new(
                PANEL,
                "Review draft",
                Node::column()
                    .width(285.0)
                    .gap(11.0)
                    .child(
                        label(
                            "Confirm that the draft is ready to share.",
                            13.0,
                            ColorRole::Secondary,
                        )
                        .wrap(true),
                    )
                    .child(
                        Node::row()
                            .gap(8.0)
                            .children([close(), action(61_018, "Confirm")]),
                    ),
            )
            .on_dismiss(CLOSE)
            .into(),
        ),
        _ => None,
    };
    vec![
        card(
            "Popup, popover and dialog",
            "Use Escape or the Close button. Dialog keeps keyboard focus inside.",
            Node::column()
                .gap(9.0)
                .child(launchers)
                .child(Tooltip::new(
                    HINT,
                    TIP,
                    "Tooltips open from a mouse or keyboard focus.",
                ))
                .children(overlay),
        ),
        card(
            "Retained portal",
            "Type a note, increment the counter and move the same editor through three placements.",
            inline,
        ),
    ]
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    let window = action.window;
    match (action.kind, action.id) {
        (ActionKind::Press, MOVE | INLINE) => {
            let state = key(window, "mount");
            model.set(&state, ((model.number(&state) + 1) % 3).to_string());
        }
        (ActionKind::Press, 61_019) => model.set(key(window, "mount"), "0"),
        (ActionKind::Press, POPUP | POPOVER | DIALOG) => {
            let state = key(window, "open");
            let next = if model.number(&state) == action.id as i64 {
                0
            } else {
                action.id
            };
            model.set(state, next.to_string());
        }
        (ActionKind::Press, CLOSE) => model.set(key(window, "open"), ""),
        (ActionKind::Press, 61_018) => {
            if model.number(&key(window, "open")) == POPUP as i64 {
                commands.push(WindowCommand::CopyText("Project Atlas".into()));
            }
            model.set(key(window, "open"), "");
        }
        (ActionKind::Change, NOTE) => model.set(key(window, "note"), &action.value),
        _ => return Scope::dispatch(model, action, commands, EDITOR.key(), editor),
    }
    true
}
