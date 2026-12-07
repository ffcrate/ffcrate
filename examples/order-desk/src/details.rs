use crate::orders::{ORDERS, Order};
use ffcrate::{
    Action, ActionKind, Button, Field, Model, NavigationStack, Node, Screen, Semantic, View,
};

const BACK: u64 = 30;
const EDIT_NOTE: u64 = 31;
const SAVE_NOTE: u64 = 32;

// docs:stack
pub(crate) fn stack(model: &Model, window: u64) -> NavigationStack {
    NavigationStack::load(model, window, "order-desk", "/")
}

pub(crate) fn order_at(entry: &Screen) -> Option<&'static Order> {
    let id = entry
        .route()
        .strip_prefix("/orders/")?
        .parse::<u64>()
        .ok()?;
    ORDERS.iter().find(|order| order.id == id)
}

pub(crate) fn open_order(model: &mut Model, action: &Action, stack: &mut NavigationStack) {
    if action.kind == ActionKind::Press
        && let Some(order) = ORDERS.iter().find(|order| order.id == action.id)
    {
        stack.push(model, format!("/orders/{}", order.id));
    }
}
// docs:end

pub(crate) fn screen(
    model: &Model,
    view: &View,
    entry: &Screen,
    order: &Order,
    forms: bool,
) -> Node {
    let page = Node::column()
        .gap(10.0)
        .child(Button::new(entry.key(2), BACK, "Back to orders"))
        .child(Node::heading(1).text(format!("Order {}", order.id)))
        .child(Node::label().text(order.title));
    if forms {
        page.child(note_editor(model, entry, note_key(view.window, order.id)))
    } else {
        page
    }
}

fn note_key(window: u64, id: u64) -> String {
    format!("orders:{window}:{id}:saved-note")
}

// docs:form
fn note_editor(model: &Model, entry: &Screen, key: String) -> Node {
    let saved = model.get(&key);
    let draft = if entry.get(model, "edited") == "yes" {
        entry.get(model, "draft")
    } else {
        saved
    };
    Node::column()
        .gap(8.0)
        .child(Field::new(entry.key(3), EDIT_NOTE, "Handoff note").value(draft))
        .child(Button::new(entry.key(4), SAVE_NOTE, "Save note"))
        .child(
            Node::label()
                .semantic(Semantic::Status)
                .text(entry.get(model, "message")),
        )
}

fn validate_note(text: &str) -> Result<&str, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        Err("Enter a note before saving")
    } else if text.chars().count() > 120 {
        Err("Use 120 characters or fewer")
    } else {
        Ok(text)
    }
}
// docs:end

// docs:save
pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    stack: &mut NavigationStack,
    order: &Order,
    forms: bool,
) {
    let entry = stack.current();
    match (action.id, action.kind) {
        (BACK, ActionKind::Press) => {
            stack.pop(model);
        }
        (EDIT_NOTE, ActionKind::Change) if forms => {
            entry.set(model, "edited", "yes");
            entry.set(model, "draft", &action.value);
            entry.set(model, "message", "");
        }
        (SAVE_NOTE, ActionKind::Press) if forms => {
            let key = note_key(action.window, order.id);
            let input = if entry.get(model, "edited") == "yes" {
                entry.get(model, "draft")
            } else {
                model.get(&key)
            };
            match validate_note(input) {
                Ok(note) => {
                    model.set(key, note.to_owned());
                    entry.set(model, "edited", "");
                    entry.set(model, "message", "Note saved");
                }
                Err(message) => entry.set(model, "message", message),
            }
        }
        _ => {}
    }
}
// docs:end
