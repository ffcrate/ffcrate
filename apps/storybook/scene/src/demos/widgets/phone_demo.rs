use ffcrate::{Action, ColorRole, Model, Node, PhoneInput, PhoneInputState, WindowCommand};

use crate::{card, catalog::StoryView, label};

const PHONE: u64 = 65_112;

fn field() -> PhoneInput {
    PhoneInput::new(PHONE, PHONE, "Mobile number")
}

fn state(model: &Model, window: u64) -> PhoneInputState {
    let preferred = ffcrate::phone::Country::find("US").unwrap();
    PhoneInputState::load(model, window, PHONE, "", preferred)
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let phone = state(cx.model, cx.view.window);
    vec![card(
        "Mobile number",
        "Search by country or dialing code. Paste an international number to select its region.",
        Node::column()
            .gap(7.0)
            .width(386.0)
            .flex_shrink(1.0)
            .child(field().render(&phone))
            .child(label(
                phone
                    .number()
                    .e164()
                    .unwrap_or_else(|| "Enter a complete number".into()),
                13.0,
                ColorRole::Secondary,
            )),
    )]
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    if action.id != PHONE {
        return false;
    }
    let mut phone = state(model, action.window);
    if !field().update(&mut phone, action, commands) {
        return false;
    }
    phone.store(model, action.window, PHONE);
    true
}
