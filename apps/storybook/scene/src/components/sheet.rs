use ffcrate::{Action, ActionKind, Button, ButtonVariant, ColorRole, Field, GlobalId, Model, Node};
use ffcrate_bottom_sheet::{BottomSheet, Detent, Mode, State};

use super::{Args, geometry, store_key};

const ID: GlobalId = GlobalId::new(214_510);
const ACTION: u64 = 214_511;
const NOTE: u64 = 214_520;
const DETENTS: &[Detent] = &[
    Detent::Points(175.0),
    Detent::Fraction(0.58),
    Detent::Fraction(0.94),
];

fn sheet(args: &Args<'_>) -> BottomSheet<'static> {
    let mode = if args.parameter("mode") == "persistent" {
        Mode::Persistent
    } else {
        Mode::Modal
    };
    BottomSheet::new(ID, ACTION, "Project filters", DETENTS)
        .mode(mode)
        .dismiss_on_backdrop(args.parameter("dismiss") != "off")
        .dismiss_on_drag(args.parameter("drag-dismiss") != "off")
        .sequential(args.parameter("sequential") == "on")
}

fn note(window: u64) -> String {
    store_key(window, "bottom-sheet", "note")
}

pub(super) fn view(args: &Args<'_>) -> Node {
    let sheet = sheet(args);
    let state = State::load(args.model, args.window, ID);
    let (size, insets) = geometry(args.model, args.window);
    let header = Node::row()
        .gap(10.0)
        .padding_xy(16.0, 0.0)
        .align(ffcrate::Align::Center)
        .child(
            Node::heading(2)
                .text("Project filters")
                .bold(true)
                .font_size(19.0)
                .flex(1.0),
        )
        .child(sheet.close_button("Close"));
    let body = std::iter::once(Node::from(
        Field::new(NOTE, NOTE, "Note")
            .placeholder("Type with the keyboard open")
            .value(args.model.get(&note(args.window))),
    ))
    .chain((1..=16).map(|row| {
        Node::label()
            .text(format!("Project {row:02}"))
            .padding(10.0)
            .background_role(ColorRole::Control)
            .radius(7.0)
    }));
    let footer = Node::column().padding_xy(16.0, 4.0).child(
        Button::new(214_524, sheet.close_action(), "Apply filters").variant(ButtonVariant::Primary),
    );
    Node::column()
        .gap(9.0)
        .child(
            Button::new(214_521, sheet.open_action(), "Open sheet").variant(ButtonVariant::Primary),
        )
        .child(
            Node::label()
                .text(state.index().map_or_else(
                    || "Closed".into(),
                    |index| format!("Snap point {} of {}", index + 1, DETENTS.len()),
                ))
                .semantic(ffcrate::Semantic::Status)
                .color_role(ColorRole::Secondary),
        )
        .children(sheet.render(state, size, insets, Some(header), body, Some(footer)))
}

pub(super) fn reset(model: &mut Model, window: u64) {
    State::default().store(model, window, ID);
    model.set(note(window), "");
}

pub(super) fn update(model: &mut Model, action: &Action) -> bool {
    if action.id == NOTE && action.kind == ActionKind::Change {
        model.set(note(action.window), &action.value);
        return true;
    }
    let args = Args::for_action(model, action, "bottom-sheet");
    let sheet = sheet(&args);
    let mut state = State::load(model, action.window, ID);
    if action.id == sheet.open_action() && action.kind == ActionKind::Press {
        let index = match args.parameter("detent") {
            "compact" => 0,
            "large" => 2,
            _ => 1,
        };
        state.snap_to(index);
    } else {
        let (size, insets) = geometry(model, action.window);
        if sheet.update(&mut state, action, size, insets).is_none() {
            return false;
        }
    }
    state.store(model, action.window, ID);
    true
}
