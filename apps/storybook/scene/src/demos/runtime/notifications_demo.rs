use ffcrate::{
    Action, ActionKind, Align, ColorRole, FlexWrap, GlobalId, Model, Node, SegmentedOption,
    SegmentedRadioGroup, Semantic, ToastPosition, ToastViewport, WindowCommand, WindowSpec,
    notifications::{
        Capabilities, Capability, Notification, NotificationAction, NotificationEvent,
        NotificationState, Operation, Permission, Request, Toast, ToastAction, ToastEvent,
        ToastKind, ToastLifetime, ToastQueue,
    },
};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{button, caption, card, catalog::StoryView, label, title};

const VIEWPORT: u64 = 0x5ef2_2a7d_3e68_a300;
const TOAST: u64 = 236_000;
const SHOW: u64 = 236_001;
const START: u64 = 236_002;
const FINISH: u64 = 236_003;
const UNDO: u64 = 236_004;
const BURST: u64 = 236_005;
const CLEAR_TOASTS: u64 = 236_006;
const ERROR: u64 = 236_007;
const MOVE: u64 = 236_008;
const PERSISTENT: u64 = 236_009;
const CHECK: u64 = 236_010;
const ASK: u64 = 236_011;
const POST: u64 = 236_012;
const SCHEDULE: u64 = 236_013;
const INVENTORY: u64 = 236_014;
const CANCEL: u64 = 236_015;
const CLEAR: u64 = 236_016;
const CAP_REPLY: u64 = 236_020;
const PERMISSION_REPLY: u64 = 236_021;
const SYSTEM_REPLY: u64 = 236_022;
const LIST_REPLY: u64 = 236_023;
const LIMIT: u64 = 236_024;
const NOTICE: &str = "storybook-report";
const CENTER_ROUTE: &str = "notifications-center:";

fn key(window: u64, field: &str) -> String {
    format!("notifications:{window}:{field}")
}

fn queue(model: &Model, window: u64) -> ToastQueue {
    ToastQueue::from_snapshot(model.get(&key(window, "toasts"))).unwrap_or_default()
}

fn viewport(model: &Model, window: u64) -> ToastViewport {
    let position = if model.get(&key(window, "position")) == "top" {
        ToastPosition::TopEnd
    } else {
        ToastPosition::BottomEnd
    };
    ToastViewport::new(GlobalId::new(VIEWPORT), TOAST)
        .position(position)
        .list_open(model.get(&key(window, "list")) == "open")
}

pub fn toast_viewport(model: &Model, window: u64) -> Node {
    viewport(model, window).render(&queue(model, window))
}

pub(crate) fn center_view(model: &Model, route: &str) -> Option<Node> {
    let origin = route.strip_prefix(CENTER_ROUTE)?.parse().ok()?;
    Some(viewport(model, origin).render_list(&queue(model, origin)))
}

fn controls(items: &[(&str, u64, bool)]) -> Node {
    Node::row().flex_wrap(FlexWrap::Wrap).gap(8.0).children(
        items
            .iter()
            .map(|&(label, id, primary)| button(label, id, primary)),
    )
}

fn capability_names(caps: Capabilities) -> String {
    let labels: Vec<_> = [
        (Capability::Display, "delivery"),
        (Capability::Schedule, "schedule"),
        (Capability::Actions, "buttons"),
        (Capability::Inventory, "inventory"),
        (Capability::Channels, "channels"),
        (Capability::Badge, "badges"),
        (Capability::Push, "Web Push"),
        (Capability::ApplePush, "APNs registration"),
        (Capability::DismissEvents, "dismissal events"),
    ]
    .into_iter()
    .filter(|(cap, _)| caps.supports(*cap))
    .map(|(_, label)| label)
    .collect();
    if labels.is_empty() {
        "None reported for this host".into()
    } else {
        labels.join(" · ")
    }
}

fn status(value: &str, default: &str) -> Node {
    Node::label()
        .semantic(Semantic::Status)
        .text(if value.is_empty() { default } else { value })
        .font_size(13.0)
        .wrap(true)
        .color_role(ColorRole::Secondary)
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let model = cx.model;
    let window = cx.view.window;
    let caps = model
        .get(&key(window, "caps"))
        .parse::<u16>()
        .ok()
        .map(Capabilities);
    let schedule = caps.is_none_or(|caps| caps.supports(Capability::Schedule));
    let display = caps.is_none_or(|caps| caps.supports(Capability::Display));
    let inventory = caps.is_none_or(|caps| caps.supports(Capability::Inventory));
    let toast_state = queue(model, window);
    let pending = toast_state.pending_count();
    let visible = toast_state.visible().count();
    let delivered = NotificationEvent::decode(model.get(&key(window, "inventory")));
    let mut entries = Node::column().gap(6.0);
    if let Some(NotificationEvent::Inventory(records)) = delivered {
        if records.is_empty() {
            entries = entries.child(caption("No pending or delivered FFCrate notifications."));
        }
        for entry in records {
            entries = entries.child(
                Node::row()
                    .align(Align::Center)
                    .gap(9.0)
                    .child(label(
                        match entry.state {
                            NotificationState::Pending => "Scheduled",
                            NotificationState::Delivered => "Delivered",
                        },
                        12.0,
                        ColorRole::Accent,
                    ))
                    .child(
                        label(
                            format!("{} · {}", entry.title, entry.id),
                            13.0,
                            ColorRole::Text,
                        )
                        .wrap(true),
                    ),
            );
        }
    }
    vec![
        card(
            "In-app toast",
            "The top edge fills as a timed toast runs. Hover over it or focus a button to pause. Start job and Offer undo show toasts that stay open.",
            Node::column().gap(10.0)
                .child(controls(&[("Show success", SHOW, true), ("Show error", ERROR, false),
                    ("Start job", START, false), ("Finish job", FINISH, false)]))
                .child(controls(&[("Offer undo", UNDO, false), ("Show persistent", PERSISTENT, false), ("Queue eight", BURST, false),
                    ("Move viewport", MOVE, false), ("Clear toasts", CLEAR_TOASTS, false)]))
                .child(Node::row().gap(8.0).align(Align::Center).flex_wrap(FlexWrap::Wrap)
                    .child(caption("Banners on screen"))
                    .child(SegmentedRadioGroup::new(236_030, LIMIT, "Banners on screen",
                        (1..=5).map(|count| SegmentedOption::new(236_030 + count, count, count.to_string())))
                        .selected(toast_state.visible_limit() as u64)))
                .child(caption(format!("{visible} visible · {pending} queued")))
                .child(status(model.get(&key(window, "toast-result")), "Toast actions will appear here.")),
        ),
        card(
            "System notifications",
            "These controls send a demo report to the operating system or browser.",
            Node::column().gap(10.0)
                .child(controls(&[("Check support", CHECK, false), ("Allow notifications", ASK, true)]))
                .child(status(model.get(&key(window, "permission")), "Permission has not been queried."))
                .child(caption(caps.map_or_else(|| "Check support to see available system features.".into(), capability_names)))
                .child(Node::row().flex_wrap(FlexWrap::Wrap).gap(8.0)
                    .child(button("Send now", POST, true).enabled(display))
                    .child(button("Schedule in 1 minute", SCHEDULE, false).enabled(schedule))
                    .child(button("List notifications", INVENTORY, false).enabled(inventory))
                    .child(button("Cancel demo notification", CANCEL, false).enabled(display))
                    .child(button("Clear all", CLEAR, false).enabled(display)))
                .child(status(model.get(&key(window, "system-result")), "Delivery and action results will appear here."))
                .child(entries),
        ),
        Node::column().gap(5.0)
            .child(title("Delivery timing", 15.0))
            .child(caption("Scheduled notifications use the OS clock. Web Push uses a server and a browser subscription.")),
    ]
}

fn system_reply(model: &mut Model, action: &Action) -> bool {
    let window = action.window;
    let Some(event) = action.notification_event() else {
        return false;
    };
    let message: String = match (action.id, &event) {
        (CAP_REPLY, NotificationEvent::Capabilities(caps)) => {
            model.set(key(window, "caps"), caps.0.to_string());
            return true;
        }
        (PERMISSION_REPLY, NotificationEvent::Permission(permission)) => {
            model.set(
                key(window, "permission"),
                match permission {
                    Permission::Granted => "Notifications are allowed.",
                    Permission::Denied => "Notifications are disabled for this application.",
                    Permission::NotDetermined => "Permission can be requested.",
                    Permission::Provisional => "Quiet delivery is allowed.",
                    Permission::Unsupported => "System notification permission is unavailable.",
                },
            );
            return true;
        }
        (LIST_REPLY, NotificationEvent::Inventory(records)) => {
            model.set(key(window, "inventory"), event.encode());
            format!("{} notifications in the inventory.", records.len())
        }
        (0, NotificationEvent::Activated(item)) if item.id == NOTICE => {
            format!(
                "Opened report 1042 · {}",
                item.action.as_deref().unwrap_or("notification body")
            )
        }
        (0, NotificationEvent::Dismissed(id)) if id == NOTICE => {
            "The system notification was dismissed.".into()
        }
        (SYSTEM_REPLY, NotificationEvent::Posted { state, .. }) => match state {
            NotificationState::Delivered => "The system accepted the demo notification.".into(),
            NotificationState::Pending => "The system scheduled the demo notification.".into(),
        },
        (SYSTEM_REPLY, NotificationEvent::Cancelled(_)) => {
            "The demo notification was cancelled.".into()
        }
        (SYSTEM_REPLY, NotificationEvent::Cleared) => "FFCrate notifications were cleared.".into(),
        (
            CAP_REPLY | PERMISSION_REPLY | SYSTEM_REPLY | LIST_REPLY,
            NotificationEvent::Error { message, .. },
        ) => message.clone(),
        _ => return false,
    };
    model.set(key(window, "system-result"), message);
    true
}

fn now_ms() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        // This demo only offers scheduling on OS hosts with a persistent alarm.
        0
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    if action.kind == ActionKind::Notification {
        return system_reply(model, action);
    }
    let window = action.window;
    if action.id == LIMIT && action.kind == ActionKind::ItemPress {
        if let Some(limit) = action.item {
            let mut current = queue(model, window);
            current.set_visible_limit(limit as usize);
            model.set(key(window, "toasts"), current.snapshot());
        }
        return true;
    }
    if action.id == TOAST {
        let toast_viewport = viewport(model, window);
        if let Some(open) = toast_viewport.list_request(action) {
            if open && !action.route.starts_with('/') && !crate::mobile_gallery::is_mobile(model) {
                commands.push(WindowCommand::Show(WindowSpec::new(
                    "Notifications",
                    format!("{CENTER_ROUTE}{window}"),
                    460,
                    590,
                )));
            } else {
                model.set(key(window, "list"), if open { "open" } else { "" });
            }
            return true;
        }
        let mut current = queue(model, window);
        let Some(event) = toast_viewport.update(&mut current, action) else {
            return false;
        };
        let result = match event {
            ToastEvent::Invoked { action: 1, .. } => {
                current.upsert(Toast::new(45, "Report restored").kind(ToastKind::Success));
                "Undo restored the report.".into()
            }
            ToastEvent::Invoked { action, .. } => format!("Toast action {action}"),
            ToastEvent::Dismissed { reason, .. } => format!("Toast dismissed · {reason:?}"),
        };
        model.set(key(window, "toasts"), current.snapshot());
        model.set(key(window, "toast-result"), result);
        return true;
    }
    if action.kind != ActionKind::Press {
        return false;
    }
    let send = |commands: &mut Vec<WindowCommand>, callback, operation| {
        commands.push(WindowCommand::Notification(Request::new(
            callback, operation,
        )));
    };
    match action.id {
        CHECK => {
            send(commands, CAP_REPLY, Operation::Capabilities);
            send(commands, PERMISSION_REPLY, Operation::Permission);
        }
        ASK => send(commands, PERMISSION_REPLY, Operation::RequestPermission),
        POST | SCHEDULE => {
            let caps = model
                .get(&key(window, "caps"))
                .parse()
                .ok()
                .map(Capabilities);
            let mut notice = Notification::new(NOTICE, "Project summary is ready")
                .body("Order 1042 · quality check complete")
                .activation("/notifications/", "order=1042");
            if caps.is_some_and(|caps| caps.supports(Capability::Actions)) {
                notice = notice.action(NotificationAction::new("review", "Review report"));
            }
            if action.id == SCHEDULE {
                if now_ms() == 0 {
                    return true;
                }
                notice = notice.at(now_ms() + 60_000);
            }
            send(commands, SYSTEM_REPLY, Operation::Post(notice));
        }
        INVENTORY => send(commands, LIST_REPLY, Operation::Inventory),
        CANCEL => {
            model.set(key(window, "inventory"), "");
            send(commands, SYSTEM_REPLY, Operation::Cancel(NOTICE.into()));
        }
        CLEAR => {
            model.set(key(window, "inventory"), "");
            send(commands, SYSTEM_REPLY, Operation::Clear);
        }
        MOVE => {
            let field = key(window, "position");
            let position = if model.get(&field) == "top" {
                "bottom"
            } else {
                "top"
            };
            model.set(field, position);
        }
        SHOW | START | FINISH | UNDO | BURST | CLEAR_TOASTS | ERROR | PERSISTENT => {
            let mut current = queue(model, window);
            match action.id {
                SHOW => {
                    current.upsert(
                        Toast::new(41, "Project summary exported")
                            .message("The Excel file is ready.")
                            .kind(ToastKind::Success),
                    );
                }
                ERROR => {
                    current.upsert(
                        Toast::new(46, "Export failed")
                            .message("Check the selected report period.")
                            .kind(ToastKind::Error),
                    );
                }
                START => {
                    current.upsert(
                        Toast::new(42, "Preparing the report")
                            .message("Thirty-five percent of the source data has been processed.")
                            .kind(ToastKind::Loading)
                            .progress(350),
                    );
                }
                FINISH => {
                    current.upsert(
                        Toast::new(42, "Report generated")
                            .message("The original notification was updated in place.")
                            .kind(ToastKind::Success),
                    );
                }
                UNDO => {
                    current.upsert(
                        Toast::new(43, "Draft removed")
                            .message("Restore the draft before closing this notification.")
                            .kind(ToastKind::Warning)
                            .action(ToastAction::new(1, "Undo")),
                    );
                }
                PERSISTENT => {
                    current.upsert(
                        Toast::new(47, "Report is ready to review")
                            .message("This notification stays open until dismissed.")
                            .lifetime(ToastLifetime::Persistent),
                    );
                }
                BURST => {
                    for id in 1..=8 {
                        current.upsert(
                            Toast::new(50 + id, format!("Queued notification {id}"))
                                .message("Each timer runs while its banner is visible.")
                                .lifetime(ToastLifetime::Timed(18_000)),
                        );
                    }
                }
                CLEAR_TOASTS => current.clear(),
                _ => {}
            }
            model.set(key(window, "toasts"), current.snapshot());
        }
        _ => return false,
    }
    true
}
