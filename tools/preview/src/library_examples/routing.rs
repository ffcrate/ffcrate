use super::Style;

// docs:imports
use ffcrate::{Button, NavigationStack, Node, component, hooks::Scope, view};
// docs:end

#[component]
pub(super) fn example(cx: &mut Scope<'_>, style: Style) -> Node {
    // docs:state
    let window = cx.window();
    let open = on_press(|e| {
        NavigationStack::load(e.model, window, "orders", "/orders/").push(e.model, "/orders/42/");
    });
    let back = on_press(|e| {
        NavigationStack::load(e.model, window, "orders", "/orders/").pop(e.model);
    });
    let stack = NavigationStack::load(cx.model(), window, "orders", "/orders/");
    let detail = stack.can_pop();
    let page = stack.current();
    let (action, caption) = if detail {
        (back, "Back to")
    } else {
        (open, "Open Project Atlas")
    };
    // docs:end
    match style {
        Style::Node => {
            // docs:node
            stack.render(|screen| {
                let input = if detail {
                    Node::spacer()
                } else {
                    Node::input()
                        .key(screen.key(1))
                        .placeholder("List draft")
                };
                Node::column()
                    .gap(8.0)
                    .child(Node::label().text(page.route()))
                    .child(input)
                    .child(Button::new(action, action, caption))
            })
            // docs:end
        }
        Style::Jsx => {
            // docs:jsx
            stack.render(|screen| {
                let input = if detail {
                    view! { <Spacer/> }
                } else {
                    view! { <Input key={screen.key(1)} placeholder="List draft"/> }
                };
                view! {
                    <Column gap={8.0}>
                        <Text text={page.route()}/>{input}
                        <Button key={action} action={action} label={caption}/>
                    </Column>
                }
            })
            // docs:end
        }
        Style::Usage => {
            // docs:usage
            stack.render(|_| {
                view! {
                    <Column gap={8.0}>
                        <Text text={page.route()}/>
                        <Button key={action} action={action} label={caption}/>
                    </Column>
                }
            })
            // docs:end
        }
    }
}
