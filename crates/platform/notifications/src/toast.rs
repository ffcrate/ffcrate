use alloc::{collections::VecDeque, string::String};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastKind {
    #[default]
    Info,
    Success,
    Warning,
    Error,
    Loading,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastLifetime {
    Timed(u32),
    Persistent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastAction {
    pub id: u64,
    pub label: String,
    pub dismiss: bool,
}

impl ToastAction {
    pub fn new(id: u64, label: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            dismiss: true,
        }
    }

    pub const fn keep_open(mut self) -> Self {
        self.dismiss = false;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub title: String,
    pub message: String,
    pub lifetime: ToastLifetime,
    pub progress: Option<u16>,
    pub actions: [Option<ToastAction>; 2],
}

impl Toast {
    pub fn new(id: u64, title: impl Into<String>) -> Self {
        Self {
            id,
            title: title.into(),
            message: String::new(),
            kind: ToastKind::Info,
            lifetime: ToastLifetime::Timed(5_000),
            progress: None,
            actions: [None, None],
        }
    }

    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = message.into();
        self
    }

    pub fn kind(mut self, kind: ToastKind) -> Self {
        self.kind = kind;
        if kind == ToastKind::Loading {
            self.lifetime = ToastLifetime::Persistent;
        }
        self
    }

    pub const fn lifetime(mut self, lifetime: ToastLifetime) -> Self {
        self.lifetime = lifetime;
        self
    }

    /// Determinate progress in thousandths.
    pub fn progress(mut self, value: u16) -> Self {
        self.progress = Some(value.min(1_000));
        self
    }

    /// Actionable toasts stay visible until the user makes a choice. Set a
    /// lifetime after adding the actions when the action is optional.
    pub fn action(mut self, action: ToastAction) -> Self {
        if let Some(slot) = self.actions.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(action);
            self.lifetime = ToastLifetime::Persistent;
        }
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastDismissal {
    Close,
    Swipe,
    Timeout,
    Programmatic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastEvent {
    Dismissed { id: u64, reason: ToastDismissal },
    Invoked { id: u64, action: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastEntry {
    pub toast: Toast,
    /// Changes on replacement, allowing the host to reject a stale expiration.
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastInsertion {
    Visible,
    Queued,
    Replaced,
    Full,
}

/// FIFO with bounded backpressure. Replacements keep their position and ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastQueue {
    pub(crate) entries: VecDeque<ToastEntry>,
    pub(crate) visible: usize,
    pub(crate) pending: usize,
    pub(crate) revision: u64,
}

pub(crate) const MAX_VISIBLE: usize = 8;

impl Default for ToastQueue {
    fn default() -> Self {
        Self::new(3, 32)
    }
}

impl ToastQueue {
    pub fn new(visible: usize, pending: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            visible: visible.clamp(1, MAX_VISIBLE),
            pending: pending.min(128),
            revision: 0,
        }
    }

    pub fn upsert(&mut self, toast: Toast) -> ToastInsertion {
        let full = self.entries.len() >= self.visible + self.pending;
        let previous = self
            .entries
            .iter_mut()
            .find(|entry| entry.toast.id == toast.id);
        if previous.is_none() && full {
            return ToastInsertion::Full;
        }
        self.revision = self.revision.wrapping_add(1).max(1);
        let entry = ToastEntry {
            toast,
            revision: self.revision,
        };
        if let Some(previous) = previous {
            *previous = entry;
            return ToastInsertion::Replaced;
        }
        self.entries.push_back(entry);
        if self.pending_count() == 0 {
            ToastInsertion::Visible
        } else {
            ToastInsertion::Queued
        }
    }

    pub fn visible(&self) -> impl DoubleEndedIterator<Item = &ToastEntry> + ExactSizeIterator {
        self.entries.iter().take(self.visible)
    }

    /// All active and waiting notifications, in arrival order.
    pub fn entries(&self) -> impl ExactSizeIterator<Item = &ToastEntry> {
        self.entries.iter()
    }

    pub fn visible_limit(&self) -> usize {
        self.visible
    }

    /// Set the number of banners shown at once. Existing entries keep their order.
    pub fn set_visible_limit(&mut self, visible: usize) {
        self.visible = visible.clamp(1, MAX_VISIBLE);
    }

    pub fn pending_count(&self) -> usize {
        self.entries.len().saturating_sub(self.visible)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn dismiss(&mut self, id: u64, reason: ToastDismissal) -> Option<ToastEvent> {
        let index = self.entries.iter().position(|entry| entry.toast.id == id)?;
        self.entries.remove(index);
        Some(ToastEvent::Dismissed { id, reason })
    }

    pub fn expire(&mut self, id: u64, revision: u64) -> Option<ToastEvent> {
        self.visible()
            .any(|entry| {
                entry.toast.id == id
                    && entry.revision == revision
                    && matches!(entry.toast.lifetime, ToastLifetime::Timed(_))
            })
            .then_some(())?;
        self.dismiss(id, ToastDismissal::Timeout)
    }

    pub fn invoke(&mut self, id: u64, action: u64) -> Option<ToastEvent> {
        let dismiss = self
            .visible()
            .find(|entry| entry.toast.id == id)?
            .toast
            .actions
            .iter()
            .flatten()
            .find(|button| button.id == action)?
            .dismiss;
        if dismiss {
            self.dismiss(id, ToastDismissal::Programmatic);
        }
        Some(ToastEvent::Invoked { id, action })
    }
}
