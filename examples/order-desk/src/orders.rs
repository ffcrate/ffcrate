use ffcrate::{Action, ActionKind, Button, Model, Node, Semantic, View, view};

const SHOW_OPEN: u64 = 20;

// docs:data
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    InProgress,
    Ready,
}

pub(crate) struct Order {
    pub id: u64,
    pub title: &'static str,
    pub status: Status,
}

pub(crate) const ORDERS: &[Order] = &[
    Order {
        id: 1042,
        title: "Paper samples",
        status: Status::InProgress,
    },
    Order {
        id: 1047,
        title: "Shipping labels",
        status: Status::Ready,
    },
    Order {
        id: 1053,
        title: "Proof sheets",
        status: Status::InProgress,
    },
];
// docs:end

// docs:row
fn order_row(order: &Order, can_open: bool) -> Node {
    let status = match order.status {
        Status::InProgress => "In progress",
        Status::Ready => "Ready",
    };
    let row = view! {
        <View class="p-3 gap-2 bg-surface rounded-lg">
            <Text text={format!("#{} · {}", order.id, order.title)}/>
            <Text class="text-muted" text={status}/>
        </View>
    }
    .key(order.id)
    .semantic(Semantic::ListItem);

    if can_open {
        row.child(Button::new(
            order.id + 10_000,
            order.id,
            format!("Open {}", order.id),
        ))
    } else {
        row
    }
}
// docs:end

pub(crate) fn list_orders(entries: &[&Order], can_open: bool) -> Node {
    Node::column()
        .gap(8.0)
        .semantic(Semantic::List)
        .children(entries.iter().map(|order| order_row(order, can_open)))
}

pub(crate) fn title() -> Node {
    Node::heading(1).text("Order Desk")
}

// docs:filter
fn filter_key(window: u64) -> String {
    format!("orders:{window}:open-only")
}

pub(crate) fn open_only(model: &Model, window: u64) -> bool {
    model.get(&filter_key(window)) == "yes"
}

pub(crate) fn update_filter(model: &mut Model, action: &Action) {
    if action.id == SHOW_OPEN && action.kind == ActionKind::Press {
        let choice = if open_only(model, action.window) {
            ""
        } else {
            "yes"
        };
        model.set(filter_key(action.window), choice);
    }
}

pub(crate) fn matching_orders(only_open: bool, query: &str) -> Vec<&'static Order> {
    let query = query.trim().to_ascii_lowercase();
    ORDERS
        .iter()
        .filter(|order| {
            (!only_open || order.status == Status::InProgress)
                && order.title.to_ascii_lowercase().contains(&query)
        })
        .collect()
}
// docs:end

pub(crate) fn filter_button(only_open: bool) -> Button {
    Button::new(
        SHOW_OPEN,
        SHOW_OPEN,
        if only_open {
            "Show all orders"
        } else {
            "Show open orders"
        },
    )
}

pub(crate) fn results(entries: &[&Order], can_open: bool) -> Node {
    let result = if entries.is_empty() {
        Node::label().text("No matching orders")
    } else {
        list_orders(entries, can_open)
    };
    Node::column()
        .gap(9.0)
        .child(Node::label().semantic(Semantic::Status).text(format!(
            "{} of {} orders",
            entries.len(),
            ORDERS.len()
        )))
        .child(result)
}

pub(crate) fn screen(model: &Model, view: &View, filter: bool) -> Node {
    let only_open = filter && open_only(model, view.window);
    let entries = matching_orders(only_open, "");
    let page = Node::column().gap(10.0).child(title());
    if filter {
        page.child(filter_button(only_open))
            .child(results(&entries, false))
    } else {
        page.child(list_orders(&entries, false))
    }
}
