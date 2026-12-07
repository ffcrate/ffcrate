mod state {
    // docs:counter
    use ffcrate::{Node, component, view};

    #[component]
    fn counter() -> Node {
        let count = use_state(|| 0_u32);
        let add = on_press(|event| {
            count.update(event, |value| value.saturating_add(1));
        });
        view! { <Button action={add} label={format!("Count {}", count.get())} /> }
    }
    // docs:end
}

mod derived {
    // docs:use_derived
    use ffcrate::{Node, component, hooks::Scope, view};

    #[component]
    fn total(cx: &mut Scope<'_>) -> Node {
        let quantity = use_state(|| 3_u32);
        let total_cents = use_derived(|| *quantity.get() * 499);
        let total = format!("${}.{:02}", total_cents / 100, total_cents % 100);
        view! { <Text text={total} /> }
    }
    // docs:end
}

mod memo {
    // docs:search
    use ffcrate::{ActionKind, Node, component, hooks::Scope, view};

    #[component]
    fn search(cx: &mut Scope<'_>) -> Node {
        let query = use_state(String::new);
        let change = on(ActionKind::Change, |event| {
            query.set(event, event.action.value.clone());
        });
        let input = query.get().clone();
        let matches = use_memo(input.clone(), || {
            let needle = input.trim().to_lowercase();
            ["Atlas", "Notebook", "Wayfinder"]
                .into_iter()
                .filter(|item| item.to_lowercase().contains(&needle))
                .collect::<Vec<_>>()
        });
        view! {
            <View class="gap-2">
                <Field action={change} label="Search projects" value={input} />
                <Text text={matches.join(", ")} />
            </View>
        }
    }
    // docs:end
}

mod effect {
    // docs:use_effect
    use ffcrate::{Node, component, hooks::Scope, view};

    #[component]
    fn editor(cx: &mut Scope<'_>) -> Node {
        let field = use_element_ref();
        use_effect((), move |commands| {
            field.focus(commands);
            None
        });
        view! { <Input reference={field} placeholder="Draft" /> }
    }
    // docs:end
}

mod debug {
    // docs:use_debug_value
    use ffcrate::{Node, component, hooks::Scope, view};

    #[component]
    fn filter(cx: &mut Scope<'_>) -> Node {
        let active = use_state(|| false);
        let toggle = on_press(|event| {
            active.update(event, |previous| !previous);
        });
        let status = if *active.get() { "Open only" } else { "All" };
        use_debug_value(|| status.to_owned());
        view! { <Button action={toggle} label={status} /> }
    }
    // docs:end
}

mod value_ref {
    // docs:use_ref
    use ffcrate::{Node, component, hooks::Scope, view};

    #[component]
    fn submit(cx: &mut Scope<'_>) -> Node {
        let attempts = use_ref(|| 0_u32);
        let action = on_press(|_| {
            let previous = *attempts.borrow();
            *attempts.borrow_mut() = previous.saturating_add(1);
        });
        view! { <Button action={action} label="Submit" /> }
    }
    // docs:end
}

mod element_ref {
    // docs:use_element_ref
    use ffcrate::{Node, component, hooks::Scope, view};

    #[component]
    fn form(cx: &mut Scope<'_>) -> Node {
        let field = use_element_ref();
        let focus = on_press(|event| {
            field.focus(event.commands);
            field.select_all(event.commands);
        });
        view! {
            <View class="gap-2">
                <Input reference={field} placeholder="Order code" />
                <Button action={focus} label="Select code" />
            </View>
        }
    }
    // docs:end
}

mod imperative {
    // docs:imperative
    use ffcrate::{
        Node, component,
        hooks::{ElementRef, ImperativeRef, Scope},
        view,
    };

    struct EditorCommands {
        input: ElementRef,
    }

    #[component]
    fn editor(cx: &mut Scope<'_>, output: &ImperativeRef<EditorCommands>) -> Node {
        let input = use_element_ref();
        use_imperative_handle(output, input, move || EditorCommands { input });
        view! { <Input reference={input} placeholder="Order" /> }
    }

    #[component]
    fn form(cx: &mut Scope<'_>) -> Node {
        let editor_ref = use_imperative_ref::<EditorCommands>();
        let focus = on_press(|event| {
            if let Some(editor) = editor_ref.current() {
                editor.input.focus(event.commands);
            }
        });
        let field = cx.child("editor", |cx| editor(cx, &editor_ref));
        view! {
            <View class="gap-2">
                {field}
                <Button action={focus} label="Focus editor" />
            </View>
        }
    }
    // docs:end
}

mod context {
    // docs:context
    use ffcrate::{
        Node, component,
        hooks::{Context, Scope},
        view,
    };

    static WORKSPACE: Context<&'static str> = Context::new("example.workspace", || "Unassigned");

    #[component]
    fn badge(cx: &mut Scope<'_>) -> Node {
        let workspace = use_context(&WORKSPACE);
        view! { <Text text={*workspace} /> }
    }

    #[component]
    fn page(cx: &mut Scope<'_>) -> Node {
        let personal = use_state(|| false);
        let switch = on_press(|event| personal.update(event, |value| !value));
        let workspace = if *personal.get() { "Personal" } else { "Team" };
        let badge = cx.provide_context(&WORKSPACE, workspace, |cx| cx.child("badge", badge));
        view! {
            <View class="gap-2">
                {badge}
                <Button action={switch} label="Switch workspace" />
            </View>
        }
    }
    // docs:end
}

mod external_store {
    // docs:use_sync_external_store
    use ffcrate::{
        Node, component,
        hooks::{Scope, StoreSignal},
        view,
    };
    use std::cell::{Cell, RefCell};

    thread_local! {
        static REVISION: Cell<u32> = const { Cell::new(0) };
        static LISTENER: RefCell<Option<StoreSignal>> = const { RefCell::new(None) };
    }

    // A single subscription for this example. Use a listener map for multiple mounts.
    #[component]
    fn status(cx: &mut Scope<'_>) -> Node {
        let revision = use_sync_external_store(
            (),
            |signal| {
                LISTENER.with_borrow_mut(|listener| *listener = Some(signal));
                Box::new(|| LISTENER.with_borrow_mut(|listener| *listener = None))
            },
            || REVISION.get(),
            || 0,
        );
        let refresh = on_press(|_| {
            REVISION.set(REVISION.get().saturating_add(1));
            LISTENER.with_borrow(|listener| {
                if let Some(signal) = listener {
                    signal.notify();
                }
            });
        });
        view! { <Button action={refresh} label={format!("Revision {revision}")} /> }
    }
    // docs:end
}

mod services {
    // docs:services
    use ffcrate::{Node, hooks::Scope, view};
    use std::rc::Rc;

    struct WorkspaceName(&'static str);

    fn workspace(cx: &mut Scope<'_>) -> Node {
        let label = cx
            .use_service::<WorkspaceName>()
            .map_or("Personal", |name| name.0);
        view! { <Text text={label} /> }
    }

    fn project(cx: &mut Scope<'_>) -> Node {
        cx.provide_services(
            |services| services.insert(Rc::new(WorkspaceName("Design"))),
            |cx| cx.child("workspace", workspace),
        )
    }
    // docs:end
}

mod viewport {
    // docs:use_safe_area
    #[cfg(feature = "safe-area")]
    fn inset_panel(cx: &mut ffcrate::hooks::Scope<'_>) -> ffcrate::Node {
        let insets = cx
            .use_safe_area()
            .unwrap_or(ffcrate::SafeArea::ZERO)
            .insets();
        let padding = ffcrate::Edges {
            top: insets.top() + 12.0,
            bottom: insets.bottom() + 12.0,
            left: insets.left() + 12.0,
            right: insets.right() + 12.0,
        };
        ffcrate::view! {
            <View class="bg-canvas" padding_edges={padding}>
                <Heading level={1} text="Orders" />
            </View>
        }
    }
    // docs:end

    // docs:use_dimensions
    #[cfg(all(feature = "dimensions", feature = "orientation"))]
    fn window_size(cx: &mut ffcrate::hooks::Scope<'_>) -> ffcrate::Node {
        let width = cx
            .use_dimensions()
            .map_or(0.0, |size| size.content().width());
        let status = if width >= 700.0 { "Wide" } else { "Compact" };
        ffcrate::view! { <Text text={status} /> }
    }
    // docs:end

    // docs:use_orientation
    #[cfg(all(feature = "dimensions", feature = "orientation"))]
    fn orientation_status(cx: &mut ffcrate::hooks::Scope<'_>) -> ffcrate::Node {
        let status = cx.use_orientation().map_or_else(
            || "Orientation unavailable".into(),
            |value| format!("Screen {:?}", value.screen),
        );
        ffcrate::view! { <Text text={status} /> }
    }
    // docs:end

    // docs:use_viewport
    #[cfg(all(feature = "dimensions", feature = "orientation"))]
    fn geometry_status(cx: &mut ffcrate::hooks::Scope<'_>) -> ffcrate::Node {
        let status = match cx.use_viewport() {
            Some(snapshot) => format!(
                "{} px · {:?} · revision {}",
                snapshot.dimensions.content().width(),
                snapshot.orientation.screen,
                snapshot.revision
            ),
            None => "Waiting for window measurement".to_owned(),
        };
        ffcrate::view! { <Text text={status} /> }
    }
    // docs:end
}

mod worklets {
    // docs:worklets
    use ffcrate::{ActionKind, Node, component, hooks::Scope, view};

    // Register the worker implementation under this ID in the host.
    const PROGRAM: u64 = 39_202;

    #[component]
    fn calculate(cx: &mut Scope<'_>) -> Node {
        let status = use_state(|| "Idle".to_owned());
        let worker = use_worklet(PROGRAM);
        let run = on_press(|event| {
            status.set(event, "Running".to_owned());
            worker.spawn(event);
            worker.run(event, "48");
        });
        let cancel = on_press(|event| worker.cancel(event));
        cx.on_worklet(&worker, |event| match event.action.kind {
            ActionKind::WorkletProgress
            | ActionKind::WorkletSucceeded
            | ActionKind::WorkletFailed => status.set(event, event.action.value.clone()),
            ActionKind::WorkletCancelled => status.set(event, "Cancelled".to_owned()),
            _ => {}
        });
        view! {
            <View class="gap-2">
                <Text text={status.get()} />
                <Row class="gap-2">
                    <Button action={run} label="Calculate" />
                    <Button action={cancel} label="Cancel" />
                </Row>
            </View>
        }
    }
    // docs:end
}
