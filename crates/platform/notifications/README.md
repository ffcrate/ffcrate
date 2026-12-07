# FFCrate notifications

`ffcrate-notifications` contains a bounded toast queue and typed requests and events for system notifications. It uses Rust `core` and `alloc`. FFCrate re-exports it as `ffcrate::notifications`. The toolkit's renderers and OS hosts handle presentation and delivery.

## Toasts inside a window

Mount one `ToastViewport` at the window root and keep a `ToastQueue` per window. Forward Scene actions to `viewport.update` and use its typed `ToastEvent` to handle buttons and dismissals. A Scene can store the queue using `snapshot` and `from_snapshot`. A hook component can hold the queue directly in state.

```rust
use ffcrate::{GlobalId, ToastPosition, ToastViewport, view};
use ffcrate::notifications::{Toast, ToastKind, ToastQueue};

let mut notices = ToastQueue::default();
notices.upsert(Toast::new(27, "Preparing the report").kind(ToastKind::Loading));
notices.upsert(Toast::new(27, "Report exported").kind(ToastKind::Success));

let toasts = ToastViewport::new(GlobalId::new(10), 11)
    .position(ToastPosition::BottomEnd)
    .render(&notices);
let screen = view! { <View><Heading level={1} text="Reports" />{toasts}</View> };
```

Reuse the same ID to update a toast in place. Timed toasts start when presented. Their upper edge fills with elapsed time and pauses on hover, keyboard focus, modal overlays and window blur. A persistent toast has a steady upper edge and stays open until dismissal. To select the lifetime explicitly, use `ToastLifetime::Timed(milliseconds)` or `ToastLifetime::Persistent`. Loading toasts and toasts with an action stay open by default. The viewport supports six positions, up to two buttons per toast, custom content with `render_with`, and sideways swipe dismissal. Gestures and the dismissal button use the same queue as programmatic dismissal. Reduced motion uses the host's animation setting. In the browser, polite and assertive live regions announce changes to the message.

`ToastQueue::new(visible, pending)` controls banner count and queue capacity. The default shows three banners. Call `set_visible_limit` with a number from 1 to 8 to change the banner count without reordering the queue. At the top of the window, the most recently shown banner appears first. At the bottom, it appears last. A timed banner returned to the queue keeps its remaining time. When there are waiting toasts, **Other notifications** shows their count. The list includes active and waiting toasts.

The desktop Storybook uses `viewport.list_request(action)` to show or focus a window by route. That route includes the originating window's ID and uses `viewport.render_list(&queue)` to read its live queue. Web and mobile pass the requested visibility to `viewport.list_open(open)` to present an in-app dialog. The dialog pauses the timers until it closes.

## System notifications

Submit a `WindowCommand::Notification` from a Scene. Match its callback ID in `Scene::update` and decode the result using `action.notification_event()`. The host sends notification-body clicks, buttons and supported dismissals as unsolicited actions with ID `0`. Handle activation centrally so it works before showing a particular screen.

```rust
use ffcrate::{WindowCommand, notifications::{Notification, Operation, Request}};

let command = WindowCommand::Notification(Request::new(
    120,
    Operation::Post(
        Notification::new("report_1042", "Production report is ready")
            .body("Open the quality summary.")
            .activation("/reports/1042/", "order=1042"),
    ),
));
```

Check `Operation::Capabilities` and `Operation::Permission` before showing platform-dependent controls. Request permission from a user action. An accepted post means the host received the request. System policies such as Focus, Do Not Disturb and channel settings determine whether a banner or sound appears. IDs are stable across updates and cancellation. `Delivery::At` uses Unix milliseconds in UTC. Activation payloads are application data and should pass the same validation as other app inputs.

| Host | Delivery and inventory | Additional features |
| --- | --- | --- |
| macOS | Local and scheduled in a bundled app | Action buttons, Dock badge, dismissal callbacks and APNs registration |
| iOS | Local and scheduled | Action buttons, dismissal callbacks, badge on iOS 16+, APNs registration |
| Android | Local and inexact scheduling, with pending alarms restored at boot | Channels, action buttons and dismissal callbacks while the app process is active |
| Windows | WinRT delivery and inventory with a Start menu or MSIX identity. Scheduling is offered for MSIX identity | Protocol activation for body and action buttons |
| Browser and PWA | Local display and inventory through an active Service Worker | Actions and app badge according to browser capabilities, Web Push, and local activation when the page is closed |

### Host setup

- Apple local delivery needs a bundle identifier. APNs needs an Apple profile and the push entitlement. Use `RegisterApplePush` during startup to get the current device token, and send it to your provider. To feed activations into the same Scene API, include an `ffcrate` payload object alongside the APNs `aps` object. Include `id` and optional `route` and `payload` strings. Configure any remote action category in the app. [Apple APNs registration](https://developer.apple.com/documentation/usernotifications/registering-your-app-with-apns)
- Android apps declare `POST_NOTIFICATIONS` and the `dev.ffcrate.Notices` receiver. Add the `BOOT_COMPLETED` receiver filter and permission to restore alarms after reboot. Use `SetChannel` before referencing a custom channel. Android may delay delivery under battery restrictions. [Android notification permissions](https://developer.android.com/develop/ui/views/notifications/notification-permission) · [Notification channels](https://developer.android.com/develop/ui/views/notifications/channels) · [AlarmManager](https://developer.android.com/reference/android/app/AlarmManager)
- Windows unpackaged apps use `desktop::register_notifications` and `Application::notification_identity` with the same AppUserModelID. Register the application's URI with the package or `desktop::register_deep_link` for activation. The Windows Storybook includes `ffcrate-gallery.exe --register-notifications` to install both registrations for itself. [Windows desktop toast identity](https://learn.microsoft.com/en-us/windows/win32/shell/enable-desktop-toast-with-appusermodelid)
- Web apps serve `ffcrate::web::NOTIFICATIONS_BROWSER` as an ES module and append `ffcrate::web::NOTIFICATIONS_SERVICE_WORKER` to their scoped worker. Create `browserNotifications(base, onEvent, ready)` at startup, passing a promise that resolves when the app can accept events. The returned adapter exposes `command(callbackId, packet)` and `restore()` for cold-start activation. Dispatch the decoded event as `ActionKind::Notification` with the provided callback ID. Use HTTPS in production. The browser reports no persistent local scheduling capability. [Notifications API](https://developer.mozilla.org/en-US/docs/Web/API/Notifications_API)

### Web Push transport

Use `Operation::SubscribePush` with the public VAPID P-256 key from your server. The response contains the subscription endpoint and encryption keys. `PushStatus` and `UnsubscribePush` let the app manage the subscription. The service worker expects a JSON object with `id`, `title`, optional `body`, `route`, `payload`, `silent` and up to four `actions` with an `id` and a `label`. Browser support determines how many buttons can appear. A server sends the encrypted push to the subscription endpoint. [PushManager](https://developer.mozilla.org/en-US/docs/Web/API/PushManager)

The toolkit exposes Apple and Web Push registration. Android FCM and Windows WNS require their own provider integration. Sending remote push is the application's server responsibility.
