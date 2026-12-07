use ffcrate::{
    Action, ActionKind, AdaptiveLayout, Align, ColorRole, Distribution, Model, Node, classes,
};

use crate::{button, caption, catalog::StoryView, label, title};

const BOOKMARK: u64 = 64_100;
const PIN: u64 = 64_101;
const REFRESH: u64 = 64_102;

fn state(window: u64, action: u64) -> String {
    format!("adaptive:{window}:{action}")
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let count = |action| cx.model.number(&state(cx.view.window, action));
    let cover = Node::view()
        .background_role(ColorRole::AccentSoft)
        .padding(14.0)
        .child(Node::spacer().height(48.0))
        .child(title("Workspace", 25.0))
        .child(caption("Project Atlas · Review"))
        .child(Node::spacer().height(10.0))
        .child(
            Node::view()
                .classes(classes!("flex-row flex-wrap gap-2"))
                .child(button(
                    &format!("Bookmark {}", count(BOOKMARK)),
                    BOOKMARK,
                    true,
                ))
                .child(button(&format!("Pin {}", count(PIN)), PIN, false)),
        );
    let header = Node::view()
        .classes(classes!("flex-row"))
        .align_items(Align::Center)
        .justify_content(Distribution::SpaceBetween)
        .padding_xy(14.0, 6.0)
        .height(52.0)
        .child(title("Activity log", 17.0))
        .child(button(
            &format!("Refresh {}", count(REFRESH)),
            REFRESH,
            false,
        ));
    let stages = [
        "Draft created",
        "First sample approved",
        "Batch released",
        "Material received",
    ];
    let sheet = Node::view()
        .padding(14.0)
        .gap(8.0)
        .child(title("Activity", 20.0))
        .children((0..18).map(|index| {
            Node::view()
                .height(58.0)
                .padding_xy(10.0, 8.0)
                .gap(4.0)
                .radius(7.0)
                .background_role(ColorRole::Field)
                .child(title(stages[index % stages.len()], 14.0))
                .child(label(
                    format!("08:{:02} · Batch {}", index * 3, 2417 + index),
                    12.0,
                    ColorRole::Secondary,
                ))
        }));
    vec![
        Node::from(
            AdaptiveLayout::new(64_103, cover, header, sheet)
                .header_height(52.0)
                .cover_height(212.0)
                .radius(22.0),
        )
        .height(450.0)
        .radius(11.0)
        .border_role(ColorRole::Border),
    ]
}

pub(crate) fn update(model: &mut Model, action: &Action) -> bool {
    if action.kind != ActionKind::Press || !matches!(action.id, BOOKMARK | PIN | REFRESH) {
        return false;
    }
    let key = state(action.window, action.id);
    model.set(&key, (model.number(&key) + 1).to_string());
    true
}
