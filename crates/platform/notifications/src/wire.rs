//! Owned messages exchanged by the FFCrate hosts and reloadable scenes.
use crate::*;
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::{fmt::Write, str::Split};

pub const MAX_PACKET: usize = 256 * 1024;

pub fn hex(value: &str) -> String {
    const DIGITS: &[u8] = b"0123456789abcdef";
    let mut out = String::with_capacity(value.len() * 2);
    for byte in value.bytes() {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 15) as usize] as char);
    }
    out
}

pub fn unhex(value: &str) -> Option<String> {
    if value.len() % 2 != 0 || value.len() > MAX_PACKET {
        return None;
    }
    let bytes = value
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let high = (pair[0] as char).to_digit(16)? as u8;
            let low = (pair[1] as char).to_digit(16)? as u8;
            Some(high << 4 | low)
        })
        .collect::<Option<Vec<_>>>()?;
    String::from_utf8(bytes).ok()
}

fn field(out: &mut String, value: &str) {
    out.push('\t');
    out.push_str(&hex(value));
}

fn read(fields: &mut Split<'_, char>) -> Option<String> {
    unhex(fields.next()?)
}

fn number<T: core::str::FromStr>(fields: &mut Split<'_, char>) -> Option<T> {
    fields.next()?.parse().ok()
}

fn boolean(fields: &mut Split<'_, char>) -> Option<bool> {
    match fields.next()? {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

pub fn operation(operation: &Operation) -> String {
    match operation {
        Operation::Capabilities => "capabilities".into(),
        Operation::Permission => "permission".into(),
        Operation::RequestPermission => "request".into(),
        Operation::Inventory => "inventory".into(),
        Operation::Clear => "clear".into(),
        Operation::Cancel(id) => format!("cancel\t{}", hex(id)),
        Operation::SetBadge(count) => format!("badge\t{count}"),
        Operation::PushStatus => "push_status".into(),
        Operation::SubscribePush {
            application_server_key,
        } => format!("push_subscribe\t{}", hex(application_server_key)),
        Operation::UnsubscribePush => "push_unsubscribe".into(),
        Operation::RegisterApplePush => "apns_register".into(),
        Operation::UnregisterApplePush => "apns_unregister".into(),
        Operation::SetChannel(channel) => format!(
            "channel\t{}\t{}\t{}\t{}",
            hex(&channel.id),
            hex(&channel.name),
            hex(&channel.description),
            match channel.importance {
                Importance::Low => 0,
                Importance::Default => 1,
                Importance::High => 2,
            }
        ),
        Operation::Post(notice) => {
            let mut out = "post".to_string();
            for value in [
                &notice.id,
                &notice.title,
                &notice.body,
                &notice.channel,
                &notice.route,
                &notice.payload,
            ] {
                field(&mut out, value);
            }
            let at = match notice.delivery {
                Delivery::Now => 0,
                Delivery::At(at) => at,
            };
            write!(out, "\t{}\t{at}", u8::from(notice.silent)).unwrap();
            for action in &notice.actions {
                field(&mut out, &action.id);
                field(&mut out, &action.label);
            }
            out
        }
    }
}

pub fn decode_operation(value: &str) -> Option<Operation> {
    if value.len() > MAX_PACKET {
        return None;
    }
    let mut fields = value.split('\t');
    let result = match fields.next()? {
        "capabilities" => Operation::Capabilities,
        "permission" => Operation::Permission,
        "request" => Operation::RequestPermission,
        "inventory" => Operation::Inventory,
        "clear" => Operation::Clear,
        "cancel" => Operation::Cancel(read(&mut fields)?),
        "badge" => Operation::SetBadge(number(&mut fields)?),
        "push_status" => Operation::PushStatus,
        "push_subscribe" => Operation::SubscribePush {
            application_server_key: read(&mut fields)?,
        },
        "push_unsubscribe" => Operation::UnsubscribePush,
        "apns_register" => Operation::RegisterApplePush,
        "apns_unregister" => Operation::UnregisterApplePush,
        "channel" => Operation::SetChannel(Channel {
            id: read(&mut fields)?,
            name: read(&mut fields)?,
            description: read(&mut fields)?,
            importance: match fields.next()? {
                "0" => Importance::Low,
                "1" => Importance::Default,
                "2" => Importance::High,
                _ => return None,
            },
        }),
        "post" => {
            let mut notice = Notification {
                id: read(&mut fields)?,
                title: read(&mut fields)?,
                body: read(&mut fields)?,
                channel: read(&mut fields)?,
                route: read(&mut fields)?,
                payload: read(&mut fields)?,
                silent: boolean(&mut fields)?,
                delivery: match number(&mut fields)? {
                    0 => Delivery::Now,
                    at => Delivery::At(at),
                },
                actions: Vec::new(),
            };
            while let Some(id) = fields.next() {
                if notice.actions.len() == 4 {
                    return None;
                }
                notice
                    .actions
                    .push(NotificationAction::new(unhex(id)?, read(&mut fields)?));
            }
            Operation::Post(notice)
        }
        _ => return None,
    };
    fields.next().is_none().then_some(result)
}

impl NotificationEvent {
    pub fn encode(&self) -> String {
        match self {
            Self::Capabilities(value) => format!("caps\t{}", value.0),
            Self::Permission(value) => format!(
                "permission\t{}",
                match value {
                    Permission::Unsupported => "unsupported",
                    Permission::NotDetermined => "prompt",
                    Permission::Denied => "denied",
                    Permission::Granted => "granted",
                    Permission::Provisional => "provisional",
                }
            ),
            Self::Posted { id, state } => format!("posted\t{}\t{}", hex(id), state_name(*state)),
            Self::Cancelled(id) => format!("cancelled\t{}", hex(id)),
            Self::Cleared => "cleared".into(),
            Self::ChannelChanged(id) => format!("channel\t{}", hex(id)),
            Self::BadgeChanged(value) => format!("badge\t{value}"),
            Self::Activated(value) => format!(
                "activated\t{}\t{}\t{}\t{}",
                hex(&value.id),
                hex(value.action.as_deref().unwrap_or_default()),
                hex(&value.route),
                hex(&value.payload)
            ),
            Self::Dismissed(id) => format!("dismissed\t{}", hex(id)),
            Self::Inventory(entries) => {
                let mut out = String::from("inventory");
                for entry in entries.iter().take(256) {
                    write!(
                        out,
                        "\n{}\t{}\t{}",
                        state_name(entry.state),
                        hex(&entry.id),
                        hex(&entry.title)
                    )
                    .unwrap();
                }
                out
            }
            Self::ApplePushToken(token) => token
                .as_ref()
                .map_or_else(|| "apns".into(), |hex| format!("apns\t{hex}")),
            Self::PushSubscription(None) => "push".into(),
            Self::PushSubscription(Some(value)) => format!(
                "push\t{}\t{}\t{}",
                hex(&value.endpoint),
                hex(&value.p256dh),
                hex(&value.auth)
            ),
            Self::Error { kind, message } => format!(
                "error\t{}\t{}",
                match kind {
                    ErrorKind::Unsupported => "unsupported",
                    ErrorKind::MissingIdentity => "identity",
                    ErrorKind::PermissionDenied => "denied",
                    ErrorKind::Invalid => "invalid",
                    ErrorKind::Platform => "platform",
                    ErrorKind::Busy => "busy",
                },
                hex(message)
            ),
        }
    }

    pub fn decode(value: &str) -> Option<Self> {
        if value.len() > MAX_PACKET {
            return None;
        }
        let mut lines = value.split('\n');
        let mut fields = lines.next()?.split('\t');
        let result = match fields.next()? {
            "caps" => Self::Capabilities(Capabilities(number(&mut fields)?)),
            "permission" => Self::Permission(match fields.next()? {
                "unsupported" => Permission::Unsupported,
                "prompt" => Permission::NotDetermined,
                "denied" => Permission::Denied,
                "granted" => Permission::Granted,
                "provisional" => Permission::Provisional,
                _ => return None,
            }),
            "posted" => Self::Posted {
                id: read(&mut fields)?,
                state: state(fields.next()?)?,
            },
            "cancelled" => Self::Cancelled(read(&mut fields)?),
            "cleared" => Self::Cleared,
            "channel" => Self::ChannelChanged(read(&mut fields)?),
            "badge" => Self::BadgeChanged(number(&mut fields)?),
            "activated" => {
                let id = read(&mut fields)?;
                let action = read(&mut fields)?;
                let route = read(&mut fields)?;
                let payload = read(&mut fields)?;
                if !valid_id(&id)
                    || (!action.is_empty() && (!valid_id(&action) || action == "default"))
                    || !valid_route(&route)
                    || payload.len() > 2_048
                    || payload.contains('\0')
                {
                    return None;
                }
                Self::Activated(Activation {
                    id,
                    action: (!action.is_empty()).then_some(action),
                    route,
                    payload,
                })
            }
            "dismissed" => {
                let id = read(&mut fields)?;
                if !valid_id(&id) {
                    return None;
                }
                Self::Dismissed(id)
            }
            "inventory" => {
                let mut entries = Vec::new();
                for line in lines.by_ref() {
                    let mut entry = line.split('\t');
                    let state = state(entry.next()?)?;
                    let id = read(&mut entry)?;
                    let title = read(&mut entry)?;
                    if entries.len() == 256 || entry.next().is_some() || !valid_id(&id) {
                        return None;
                    }
                    entries.push(Entry { id, title, state });
                }
                Self::Inventory(entries)
            }
            "apns" => Self::ApplePushToken(if let Some(token) = fields.next() {
                if token.is_empty()
                    || token.len() > 512
                    || token.len() % 2 != 0
                    || !token.bytes().all(|byte| byte.is_ascii_hexdigit())
                {
                    return None;
                }
                Some(token.to_string())
            } else {
                None
            }),
            "push" => Self::PushSubscription(if let Some(endpoint) = fields.next() {
                Some(PushSubscription {
                    endpoint: unhex(endpoint)?,
                    p256dh: read(&mut fields)?,
                    auth: read(&mut fields)?,
                })
            } else {
                None
            }),
            "error" => Self::Error {
                kind: match fields.next()? {
                    "unsupported" => ErrorKind::Unsupported,
                    "identity" => ErrorKind::MissingIdentity,
                    "denied" => ErrorKind::PermissionDenied,
                    "invalid" => ErrorKind::Invalid,
                    "platform" => ErrorKind::Platform,
                    "busy" => ErrorKind::Busy,
                    _ => return None,
                },
                message: read(&mut fields)?,
            },
            _ => return None,
        };
        (fields.next().is_none() && lines.next().is_none()).then_some(result)
    }
}

fn state_name(value: NotificationState) -> &'static str {
    match value {
        NotificationState::Pending => "pending",
        NotificationState::Delivered => "delivered",
    }
}

fn state(value: &str) -> Option<NotificationState> {
    match value {
        "pending" => Some(NotificationState::Pending),
        "delivered" => Some(NotificationState::Delivered),
        _ => None,
    }
}

impl ToastQueue {
    /// Keeps the queue in a Scene model, including across Fast Refresh.
    pub fn snapshot(&self) -> String {
        let mut out = format!("1\t{}\t{}\t{}", self.visible, self.pending, self.revision);
        for entry in &self.entries {
            let toast = &entry.toast;
            let lifetime = match toast.lifetime {
                ToastLifetime::Timed(ms) => ms.to_string(),
                ToastLifetime::Persistent => "-".into(),
            };
            let progress = toast
                .progress
                .map_or_else(|| "-".into(), |value| value.to_string());
            write!(
                out,
                "\n{}\t{}\t{}\t{lifetime}\t{progress}",
                toast.id,
                entry.revision,
                match toast.kind {
                    ToastKind::Info => 0,
                    ToastKind::Success => 1,
                    ToastKind::Warning => 2,
                    ToastKind::Error => 3,
                    ToastKind::Loading => 4,
                }
            )
            .unwrap();
            field(&mut out, &toast.title);
            field(&mut out, &toast.message);
            for action in toast.actions.iter().flatten() {
                write!(out, "\t{}\t{}", action.id, u8::from(action.dismiss)).unwrap();
                field(&mut out, &action.label);
            }
        }
        out
    }

    pub fn from_snapshot(snapshot: &str) -> Option<Self> {
        if snapshot.len() > MAX_PACKET {
            return None;
        }
        let mut lines = snapshot.split('\n');
        let mut fields = lines.next()?.split('\t');
        if fields.next()? != "1" {
            return None;
        }
        let mut queue = Self::new(number(&mut fields)?, number(&mut fields)?);
        queue.revision = number(&mut fields)?;
        if fields.next().is_some() {
            return None;
        }
        for line in lines {
            let mut fields = line.split('\t');
            let id = number(&mut fields)?;
            // A lower banner limit can put existing entries in the waiting queue.
            if queue.entries.len() >= crate::toast::MAX_VISIBLE + queue.pending
                || queue.entries.iter().any(|entry| entry.toast.id == id)
            {
                return None;
            }
            let revision = number(&mut fields)?;
            let kind = match fields.next()? {
                "0" => ToastKind::Info,
                "1" => ToastKind::Success,
                "2" => ToastKind::Warning,
                "3" => ToastKind::Error,
                "4" => ToastKind::Loading,
                _ => return None,
            };
            let lifetime = match fields.next()? {
                "-" => ToastLifetime::Persistent,
                ms => ToastLifetime::Timed(ms.parse().ok()?),
            };
            let progress = match fields.next()? {
                "-" => None,
                value => Some(value.parse::<u16>().ok()?.min(1_000)),
            };
            let mut toast = Toast {
                id,
                kind,
                lifetime,
                progress,
                title: read(&mut fields)?,
                message: read(&mut fields)?,
                actions: [None, None],
            };
            for slot in &mut toast.actions {
                let Some(id) = fields.next() else { break };
                *slot = Some(ToastAction {
                    id: id.parse().ok()?,
                    dismiss: boolean(&mut fields)?,
                    label: read(&mut fields)?,
                });
            }
            if fields.next().is_some() {
                return None;
            }
            queue.entries.push_back(ToastEntry { toast, revision });
        }
        Some(queue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn a_lower_banner_limit_preserves_a_full_queue_after_restore() {
        use crate::ToastInsertion;
        let mut queue = ToastQueue::new(4, 0);
        for id in 1..=4 {
            queue.upsert(Toast::new(id, "Report"));
        }
        queue.set_visible_limit(1);
        let mut queue = ToastQueue::from_snapshot(&queue.snapshot()).unwrap();
        assert_eq!(queue.visible().count(), 1);
        assert_eq!(queue.pending_count(), 3);
        assert_eq!(queue.upsert(Toast::new(5, "Another")), ToastInsertion::Full);
        queue.set_visible_limit(4);
        assert_eq!(
            queue
                .visible()
                .map(|entry| entry.toast.id)
                .collect::<Vec<_>>(),
            [1, 2, 3, 4]
        );
    }

    #[test]
    fn packets_roundtrip_and_reject_nonlocal_activation() {
        let notice = Notification::new("shift-42", "Смена 🗓")
            .body("with\tformatting\nand a line")
            .activation("/shifts/?id=42", "{\"id\":42}")
            .action(NotificationAction::new("open", "Открыть"))
            .at(1_900_000_000_000);
        let request = Request::new(u64::MAX, Operation::Post(notice.clone()));
        assert!(request.validate().is_ok());
        assert_eq!(
            decode_operation(&operation(&request.operation)),
            Some(request.operation)
        );
        let unsafe_notice = notice.activation("//example.com", "");
        assert!(
            Request::new(1, Operation::Post(unsafe_notice))
                .validate()
                .is_err()
        );
        let event = NotificationEvent::Inventory(vec![
            Entry {
                id: "shift-42".into(),
                title: "Смена".into(),
                state: NotificationState::Pending,
            },
            Entry {
                id: "shift-41".into(),
                title: "Fertig".into(),
                state: NotificationState::Delivered,
            },
        ]);
        assert_eq!(NotificationEvent::decode(&event.encode()), Some(event));
        assert!(NotificationEvent::decode("activated\t78\t\t2f2f61\t").is_none());
    }

    #[test]
    fn queue_preserves_revision_and_promotes_only_on_dismissal() {
        let mut queue = ToastQueue::new(1, 1);
        assert_eq!(
            queue.upsert(Toast::new(1, "Loading").kind(ToastKind::Loading)),
            ToastInsertion::Visible
        );
        let old = queue.visible().next().unwrap().revision;
        assert_eq!(queue.upsert(Toast::new(2, "Next")), ToastInsertion::Queued);
        assert_eq!(queue.upsert(Toast::new(3, "Full")), ToastInsertion::Full);
        assert_eq!(
            queue.upsert(Toast::new(1, "Finished")),
            ToastInsertion::Replaced
        );
        assert!(queue.expire(1, old).is_none());
        let revision = queue.visible().next().unwrap().revision;
        assert_eq!(
            ToastQueue::from_snapshot(&queue.snapshot()),
            Some(queue.clone())
        );
        queue.expire(1, revision).unwrap();
        assert_eq!(queue.visible().next().unwrap().toast.id, 2);
    }
}
