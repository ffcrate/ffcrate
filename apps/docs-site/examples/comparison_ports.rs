mod counters {
    // docs:click-count
    use ffcrate::{Node, component, hooks::Scope, view};

    #[component]
    fn counter(cx: &mut Scope<'_>) -> Node {
        let count = use_state(|| 0u32);
        let add = on_press(|e| count.update(e, |count| count + 1));
        view! { <Button action={add} label={format!("Count {}", count.get())}/> }
    }
    // docs:end
}

mod presses {
    // docs:press-count
    use ffcrate::{Node, component, hooks::Scope, view};

    #[component]
    fn press_counter(cx: &mut Scope<'_>) -> Node {
        let presses = use_state(|| 0u32);
        let press = on_press(|e| presses.update(e, |count| count + 1));
        view! { <Button action={press} label={format!("Presses {}", presses.get())}/> }
    }
    // docs:end
}

mod reset {
    // docs:two-button-counter
    use ffcrate::{Node, component, hooks::Scope, view};

    #[component]
    fn counter_with_reset(cx: &mut Scope<'_>) -> Node {
        let count = use_state(|| 0u32);
        let add = on_press(|e| count.update(e, |count| count.saturating_add(1)));
        let reset = on_press(|e| count.set(e, 0));
        view! {
            <View>
                <Text text={format!("Count {}", count.get())}/>
                <Button action={add} label="Add"/>
                <Button action={reset} label="Reset"/>
            </View>
        }
    }
    // docs:end
}

mod orders {
    // docs:order-rows
    use ffcrate::{Node, view};

    fn orders(rows: &[(u64, &str)]) -> Node {
        let rows = rows
            .iter()
            .map(|&(id, title)| view! { <Text key={id} text={title}/> });
        view! { <View>{rows}</View> }
    }
    // docs:end

    // docs:route-title
    fn order_page(id: &str) -> ffcrate::Node {
        ffcrate::view! { <Heading level={1} text={format!("Order {id}")}/> }
    }
    // docs:end

    // docs:positive-order
    fn positive_order(id: &str) -> ffcrate::Node {
        let title = id
            .parse::<u64>()
            .ok()
            .filter(|n| (1..=9_007_199_254_740_991).contains(n))
            .map_or_else(|| "Order not found".into(), |id| format!("Order {id}"));
        ffcrate::view! { <Text text={title}/> }
    }
    // docs:end
}

mod derived {
    // docs:pieces
    fn pieces(boxes: u32) -> ffcrate::Node {
        ffcrate::view! { <Text text={format!("{} pieces", boxes * 12)}/> }
    }
    // docs:end

    // docs:materials
    use ffcrate::{ActionKind, Node, component, hooks::Scope, view};

    #[component]
    fn materials(cx: &mut Scope<'_>) -> Node {
        let query = use_state(String::new);
        let edit = on(ActionKind::Change, |e| query.set(e, e.action.value.clone()));
        let filter = query.get().trim().to_lowercase();
        let found = ["Paper", "Ink", "Cardboard"]
            .into_iter()
            .filter(|item| item.to_lowercase().contains(&filter))
            .collect::<Vec<_>>()
            .join(", ");
        view! {
            <View>
                <Field action={edit} label="Search materials" value={query.get()}/>
                <Text text={found}/>
            </View>
        }
    }
    // docs:end
}

mod counter_state {
    // docs:counter-reducer
    enum Message {
        Add,
        Reset,
    }

    fn update(count: &mut u32, message: Message) {
        *count = match message {
            Message::Add => count.saturating_add(1),
            Message::Reset => 0,
        };
    }
    // docs:end
}

mod order_command {
    // docs:validated-order
    fn open_order(id: u64) -> Result<String, &'static str> {
        (id > 0)
            .then(|| format!("Order {id}"))
            .ok_or("Invalid order")
    }
    // docs:end
}

mod forms {
    // docs:quantity-fields
    use ffcrate::{Node, view};

    fn quantity(draft: &str, valid: bool, edit: u64, save: u64) -> Node {
        view! {
            <View>
                <Field action={edit} label="Quantity" value={draft}/>
                <Button action={save} label="Save" enabled={valid}/>
            </View>
        }
    }
    // docs:end
}

mod submission {
    // docs:quantity-submit
    use ffcrate::{ActionKind, Node, component, hooks::Scope, view};
    #[component]
    fn quantity_form(cx: &mut Scope<'_>, save: impl Fn(u32)) -> Node {
        let draft = use_state(String::new);
        let edit = on(ActionKind::Change, |e| draft.set(e, e.action.value.clone()));
        let value = draft.get().parse::<u32>().ok().filter(|value| *value > 0);
        let submit = on_press(|_| value.into_iter().for_each(save));
        view! {
            <View>
                <Field action={edit} label="Quantity" value={draft.get()}/>
                <Button action={submit} label="Save" enabled={value.is_some()}/>
            </View>
        }
    }
    // docs:end
}

mod query {
    // docs:order-result
    use ffcrate::{Node, view};

    fn order(result: Option<Result<&str, &str>>) -> Node {
        match result {
            None => view! { <Text text="Loading order…"/> },
            Some(Err(message)) => view! { <Text text={message}/> },
            Some(Ok(title)) => view! { <Heading level={1} text={title}/> },
        }
    }
    // docs:end
}

mod table {
    // docs:order-columns
    const COLUMNS: [&str; 2] = ["Order", "Title"];

    fn order_cells(id: u64, title: &str) -> (u64, [String; 2]) {
        (id, [id.to_string(), title.to_owned()])
    }
    // docs:end
}

mod responsive {
    // docs:responsive-card
    use ffcrate::{Node, view};

    fn photo_card(photo: &str, open: u64) -> Node {
        view! {
            <View class="@container p-3 sm:px-6">
                <Grid class="grid-cols-1 @sm:grid-cols-3 gap-3 p-3 ps-4 border-2 border-border rounded-lg shadow-sm">
                    <Image src={photo} class="h-24 object-cover rounded-md @sm:col-span-2"/>
                    <Button action={open} label="Open" class="self-center focus:ring-2 ring-blue-500"/>
                </Grid>
            </View>
        }
    }
    // docs:end
}
