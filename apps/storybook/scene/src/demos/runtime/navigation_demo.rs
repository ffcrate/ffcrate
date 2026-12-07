use ffcrate::{Action, ActionKind, Model, NavigationStack, Node, View};

use crate::{Muted, Positive, Text, button, caption, card, field, label};

const PUSH: u64 = 440;
const POP: u64 = 441;
const REPLACE: u64 = 442;
const ROOT: u64 = 443;
const COUNT: u64 = 444;
const DRAFT: u64 = 445;
const SCROLL: u64 = 446;

fn stack(model: &Model, window: u64) -> NavigationStack {
    NavigationStack::load(model, window, "storybook", "Overview")
}

pub(crate) fn page(model: &Model, view: &View) -> Vec<Node> {
    let stack = stack(model, view.window);
    let mut path = Node::row()
        .gap(5.0)
        .align(ffcrate::Align::Center)
        .flex_wrap(ffcrate::FlexWrap::Wrap);
    for (index, screen) in stack.entries().iter().enumerate() {
        if index > 0 {
            path = path.child(
                ffcrate::BuiltinIcon::ChevronRight
                    .render(ffcrate::IconSize::Xs)
                    .color_role(Muted),
            );
        }
        path = path.child(label(screen.route(), 13.0, Positive).bold(true));
    }
    vec![
        Node::row().gap(8.0).children([
            button("Push details", PUSH, true),
            button("Back", POP, false).enabled(stack.can_pop()),
            button("Replace screen", REPLACE, false),
            button("Back to root", ROOT, false).enabled(stack.can_pop()),
        ]),
        path,
        stack.render(|screen| {
            let visits = screen.get(model, "count").parse::<u32>().unwrap_or(0);
            card(
                screen.route(),
                "Edit the draft, advance the counter and scroll. Push another screen, then return.",
                Node::column()
                    .gap(12.0)
                    .child(
                        field("", "Screen-local draft", screen.key(DRAFT), 0, false).width(380.0),
                    )
                    .child(
                        Node::row()
                            .gap(12.0)
                            .align(ffcrate::Align::Center)
                            .children([
                                button("Increment", COUNT, false),
                                label(format!("Count {visits}"), 14.0, Text).bold(true),
                            ]),
                    )
                    .child(caption(
                        "This scroll position belongs to the current screen.",
                    ))
                    .child(
                        Node::scroll_view()
                            .height(148.0)
                            .key(screen.key(SCROLL))
                            .gap(4.0)
                            .children((1..=18).map(|index| {
                                label(format!("Row {index:02}"), 13.0, Muted).height(27.0)
                            })),
                    ),
            )
        }),
    ]
}

pub(crate) fn update(model: &mut Model, action: &Action) -> bool {
    if action.kind != ActionKind::Press || !matches!(action.id, PUSH | POP | REPLACE | ROOT | COUNT)
    {
        return false;
    }
    let mut stack = stack(model, action.window);
    match action.id {
        PUSH => {
            stack.push(model, "Details");
        }
        POP => {
            stack.pop(model);
        }
        REPLACE => {
            stack.replace(model, "Replacement");
        }
        ROOT => stack.pop_to_root(model),
        COUNT => {
            let screen = stack.current();
            let count = screen.get(model, "count").parse::<u32>().unwrap_or(0);
            screen.set(model, "count", count.saturating_add(1).to_string());
        }
        _ => unreachable!(),
    }
    true
}
