use alloc::{format, string::String};

use crate::{
    Action, ActionKind, Align, BuiltinIcon, Button, ButtonSize, ColorRole, Dialog, Distribution,
    Edges, Entering, Exiting, Gesture, GestureConfig, GesturePhase, GestureRange, GlobalId,
    IconSize, Layer, LayoutPreset, LayoutTransition, MotionDirection, Node, Placement, Portal,
    Pose, Presence, PresencePreset, Progress, ProgressSize, ScrollEdgeFade, ScrollbarVisibility,
    Semantic,
    notifications::{ToastDismissal, ToastEntry, ToastEvent, ToastKind, ToastLifetime, ToastQueue},
    widgets::layers::LayerKind,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToastPosition {
    TopStart,
    TopCenter,
    TopEnd,
    BottomStart,
    BottomCenter,
    #[default]
    BottomEnd,
}

impl From<ToastPosition> for Placement {
    fn from(position: ToastPosition) -> Self {
        match position {
            ToastPosition::TopStart => Self::TopStart,
            ToastPosition::TopCenter => Self::TopCenter,
            ToastPosition::TopEnd => Self::TopEnd,
            ToastPosition::BottomStart => Self::BottomStart,
            ToastPosition::BottomCenter => Self::BottomCenter,
            ToastPosition::BottomEnd => Self::BottomEnd,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ToastTimer {
    pub(crate) callback: u64,
    pub(crate) revision: u64,
    pub(crate) milliseconds: Option<u32>,
    pub(crate) tint: ColorRole,
}

/// A nonmodal, per-window display for a `ToastQueue`. Mount it at the root
/// so toasts remain available while the app moves between screens.
pub struct ToastViewport {
    id: GlobalId,
    callback: u64,
    position: ToastPosition,
    width: f32,
    name: String,
    dismiss: String,
    more: String,
    close_list: String,
    list_open: bool,
}

impl ToastViewport {
    pub fn new(id: GlobalId, callback: u64) -> Self {
        assert!(callback != 0, "ToastViewport needs a nonzero scene action");
        Self {
            id,
            callback,
            position: ToastPosition::BottomEnd,
            width: 360.0,
            name: "Notifications".into(),
            dismiss: "Dismiss notification".into(),
            more: "Other notifications".into(),
            close_list: "Close notification list".into(),
            list_open: false,
        }
    }

    pub fn position(mut self, position: ToastPosition) -> Self {
        self.position = position;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        if width.is_finite() {
            self.width = width.clamp(160.0, 640.0);
        }
        self
    }

    pub fn labels(mut self, viewport: impl Into<String>, dismiss: impl Into<String>) -> Self {
        self.name = viewport.into();
        self.dismiss = dismiss.into();
        self
    }

    pub fn list_labels(mut self, more: impl Into<String>, close: impl Into<String>) -> Self {
        self.more = more.into();
        self.close_list = close.into();
        self
    }

    /// Show the scrollable list of active and waiting notifications.
    pub fn list_open(mut self, open: bool) -> Self {
        self.list_open = open;
        self
    }

    /// Return the requested list state for the caller to store in its model.
    pub fn list_request(&self, action: &Action) -> Option<bool> {
        if action.id != self.callback || action.kind != ActionKind::Press {
            return None;
        }
        if action.target == self.key(0, 8) {
            Some(true)
        } else if action.target == self.key(0, 9) || action.target == self.key(0, 10) {
            Some(false)
        } else {
            None
        }
    }

    pub fn render(&self, queue: &ToastQueue) -> Node {
        self.render_with(queue, |_| None)
    }

    /// Attach custom per-toast content beneath the standard message.
    pub fn render_with(
        &self,
        queue: &ToastQueue,
        extra: impl Fn(&ToastEntry) -> Option<Node>,
    ) -> Node {
        let pending = queue.pending_count();
        let top = matches!(
            self.position,
            ToastPosition::TopStart | ToastPosition::TopCenter | ToastPosition::TopEnd
        );
        let mut visible = queue.visible();
        let cards = core::iter::from_fn(|| {
            if top {
                visible.next_back()
            } else {
                visible.next()
            }
        })
        .map(|entry| self.card(entry, extra(entry)));
        let more = (pending > 0).then(|| {
            Button::new(
                self.key(0, 8),
                self.callback,
                format!("{} - {pending}", self.more),
            )
            .trailing(BuiltinIcon::ChevronDown.render(IconSize::Xs))
        });
        let mut root = Node::from(Presence::with_children(
            self.key(0, 7),
            cards.chain(more.map(|button| {
                Node::from(button)
                    .layout_transition(stack_transition())
                    .entering(Entering::preset(PresencePreset::Fade(None)).duration(160))
                    .exiting(Exiting::preset(PresencePreset::Fade(None)).duration(120))
            })),
        ))
        .width(self.width)
        .gap(8.0)
        .semantic(Semantic::ToastStack)
        .accessible_name(self.name.clone());
        root.toast_waiting = queue
            .entries()
            .skip(queue.visible_limit())
            .filter_map(|entry| {
                matches!(entry.toast.lifetime, ToastLifetime::Timed(_))
                    .then_some((self.key(entry.toast.id, 0), entry.revision))
            })
            .collect();
        if self.list_open {
            root = root.child(self.list(queue));
        }
        Portal::new(self.id, root)
            .layer(Layer {
                kind: LayerKind::Toast,
                placement: self.position.into(),
                ..Layer::centered()
            })
            .into()
    }

    /// Consume this viewport's interaction. The returned action ID belongs to
    /// the toast's own buttons, independently of the Scene callback ID.
    pub fn update(&self, queue: &mut ToastQueue, action: &Action) -> Option<ToastEvent> {
        if action.id != self.callback {
            return None;
        }
        let (id, button) = queue.visible().find_map(|entry| {
            let id = entry.toast.id;
            if action.target == self.key(id, 0) {
                return Some((id, Part::Card));
            }
            if action.target == self.key(id, 1) {
                return Some((id, Part::Close));
            }
            entry
                .toast
                .actions
                .iter()
                .enumerate()
                .find_map(|(index, button)| {
                    let button = button.as_ref()?;
                    (action.target == self.key(id, index as u64 + 2))
                        .then_some((id, Part::Action(button.id)))
                })
        })?;
        match (action.kind, button) {
            (ActionKind::ToastTimeout, Part::Card) => queue.expire(id, action.value.parse().ok()?),
            (ActionKind::Press, Part::Close) => queue.dismiss(id, ToastDismissal::Close),
            (ActionKind::PanEnd, Part::Card)
                if action.delta.x.abs() >= 58.0 && action.delta.x.abs() > action.delta.y.abs() =>
            {
                queue.dismiss(id, ToastDismissal::Swipe)
            }
            (ActionKind::Press, Part::Action(button)) => queue.invoke(id, button),
            _ => None,
        }
    }

    fn list(&self, queue: &ToastQueue) -> Node {
        let close = Button::icon(
            self.key(0, 9),
            self.callback,
            &self.close_list,
            BuiltinIcon::Close,
        )
        .size(ButtonSize::S);
        let mut panel = self
            .list_panel(queue, Some(close.into()))
            .width(self.width.max(420.0))
            .height(540.0)
            .border_role(ColorRole::Border)
            .radius(12.0);
        panel.clip_contents = true;
        Dialog::from_panel(GlobalId::new(self.key(0, 10)), self.name.clone(), panel)
            .on_dismiss(self.callback)
            .dismiss_on_outside(true)
            .into()
    }

    /// Render the current queue as a screen, for example in its own desktop window.
    pub fn render_list(&self, queue: &ToastQueue) -> Node {
        self.list_panel(queue, None)
    }

    fn list_panel(&self, queue: &ToastQueue, close: Option<Node>) -> Node {
        let count = queue.entries().len();
        let items = Node::column().gap(8.0).semantic(Semantic::List).children(
            queue.entries().enumerate().map(|(index, entry)| {
                let item = &entry.toast;
                let (icon, tint) = appearance(item.kind);
                let mut message = Node::column()
                    .gap(3.0)
                    .flex_grow(1.0)
                    .flex_shrink(1.0)
                    .child(
                        Node::label()
                            .text(&item.title)
                            .bold(true)
                            .font_size(14.0)
                            .wrap(true),
                    );
                if !item.message.is_empty() {
                    message = message.child(
                        Node::label()
                            .text(&item.message)
                            .font_size(13.0)
                            .color_role(ColorRole::Secondary)
                            .wrap(true),
                    );
                }
                message = message.child(
                    Node::label()
                        .text(if index < queue.visible_limit() {
                            "On screen"
                        } else {
                            "Waiting"
                        })
                        .font_size(11.0)
                        .color_role(ColorRole::Secondary),
                );
                Node::row()
                    .semantic(Semantic::ListItem)
                    .padding(9.0)
                    .gap(8.0)
                    .align(Align::Start)
                    .radius(8.0)
                    .background_role(ColorRole::Field)
                    .child(marker(icon, tint))
                    .child(message)
            }),
        );
        let header = Node::row()
            .align(Align::Center)
            .gap(8.0)
            .padding_xy(16.0, 13.0)
            .child(
                Node::heading(2)
                    .text(&self.name)
                    .font_size(20.0)
                    .bold(true)
                    .flex_shrink(1.0),
            )
            .child(Node::spacer().flex(1.0))
            .child(
                Node::label()
                    .text(match count {
                        0 => "No notifications".into(),
                        1 => "1 notification".into(),
                        _ => format!("{count} notifications"),
                    })
                    .font_size(12.0)
                    .color_role(ColorRole::Secondary),
            )
            .children(close);
        let list = Node::scroll_view()
            .key(self.key(0, 11))
            .accessible_name(&self.name)
            .flex(1.0)
            .scrollbar(ScrollbarVisibility::Always)
            .content_padding(Edges {
                top: 8.0,
                right: 14.0,
                bottom: 16.0,
                left: 14.0,
            })
            .scroll_edge_fade(ScrollEdgeFade::new(18.0).color_role(ColorRole::Surface))
            .child(items);
        Node::column()
            .background_role(ColorRole::Surface)
            .children([header, list])
    }

    fn card(&self, entry: &ToastEntry, extra: Option<Node>) -> Node {
        let toast = &entry.toast;
        let (icon, tint) = appearance(toast.kind);
        let close = Button::icon(
            self.key(toast.id, 1),
            self.callback,
            self.dismiss.clone(),
            BuiltinIcon::Close,
        )
        .size(ButtonSize::S);
        let mut message = Node::column()
            .gap(4.0)
            .semantic(Semantic::ToastMessage {
                urgent: toast.kind == ToastKind::Error,
            })
            .child(
                Node::row()
                    .gap(8.0)
                    .align(Align::Center)
                    .child(marker(icon, tint))
                    .child(
                        Node::label()
                            .text(&toast.title)
                            .flex(1.0)
                            .flex_shrink(1.0)
                            .font_size(14.0)
                            .bold(true)
                            .wrap(true),
                    )
                    .child(close),
            );
        if !toast.message.is_empty() {
            message = message.child(
                Node::label()
                    .text(&toast.message)
                    .font_size(13.0)
                    .color_role(ColorRole::Secondary)
                    .wrap(true),
            );
        }
        let mut card = Node::column()
            .key(self.key(toast.id, 0))
            .gap(9.0)
            .padding(11.0)
            .border_role(ColorRole::Border)
            .background_role(ColorRole::Surface)
            .radius(12.0)
            .gesture_config(GestureConfig {
                pan_activation_x: Some(GestureRange {
                    min: -14.0,
                    max: 14.0,
                }),
                pan_failure_y: Some(GestureRange {
                    min: -32.0,
                    max: 32.0,
                }),
                max_pointers: 1,
                ..GestureConfig::default()
            })
            .on_gesture(Gesture::PAN, GesturePhase::Ended, self.callback)
            .entering(
                Entering::preset(PresencePreset::Fade(None))
                    .from(Pose::IDENTITY.translate(26.0, 12.0).opacity(0.0))
                    .duration(210),
            )
            .exiting(
                Exiting::preset(PresencePreset::Fade(Some(MotionDirection::Right))).duration(160),
            )
            .layout_transition(stack_transition())
            .child(message);
        card.toast = Some(ToastTimer {
            callback: self.callback,
            revision: entry.revision,
            tint,
            milliseconds: match toast.lifetime {
                ToastLifetime::Timed(ms) => Some(ms.max(1)),
                ToastLifetime::Persistent => None,
            },
        });
        if toast.kind == ToastKind::Loading || toast.progress.is_some() {
            let mut progress = Progress::new(self.key(toast.id, 4))
                .size(ProgressSize::Small)
                .label(toast.title.clone());
            if let Some(value) = toast.progress {
                progress = progress
                    .value(f32::from(value) / 1_000.0)
                    .loading(toast.kind == ToastKind::Loading);
            }
            card = card.child(progress);
        }
        if let Some(extra) = extra {
            card = card.child(extra);
        }
        if toast.actions.iter().any(Option::is_some) {
            card =
                card.child(
                    Node::row()
                        .gap(8.0)
                        .children(toast.actions.iter().enumerate().filter_map(
                            |(index, action)| {
                                Some(self.button(
                                    toast.id,
                                    index as u64 + 2,
                                    &action.as_ref()?.label,
                                ))
                            },
                        )),
                );
        }
        card
    }

    fn button(&self, id: u64, part: u64, label: &str) -> Node {
        Node::pressable()
            .key(self.key(id, part))
            .action(self.callback)
            .padding_xy(9.0, 6.0)
            .radius(6.0)
            .classes(crate::classes!("bg-control hover:bg-control-hover ripple"))
            .child(Node::label().text(label).font_size(13.0).bold(true))
    }

    fn key(&self, id: u64, part: u64) -> u64 {
        let seed = self.id.key() ^ id.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let value = (seed ^ part.wrapping_mul(0xbf58_476d_1ce4_e5b9)).rotate_left(31);
        (value ^ value.wrapping_mul(0x94d0_49bb_1331_11eb).rotate_right(11)).max(1)
    }
}

fn stack_transition() -> LayoutTransition {
    LayoutTransition::new(LayoutPreset::Linear)
        .duration(200)
        .viewport_relative()
}

fn appearance(kind: ToastKind) -> (BuiltinIcon, ColorRole) {
    match kind {
        ToastKind::Info => (BuiltinIcon::Info, ColorRole::Info),
        ToastKind::Success => (BuiltinIcon::Check, ColorRole::Positive),
        ToastKind::Warning => (BuiltinIcon::Warning, ColorRole::WindowMinimize),
        ToastKind::Error => (BuiltinIcon::Error, ColorRole::Danger),
        ToastKind::Loading => (BuiltinIcon::MoreHorizontal, ColorRole::Accent),
    }
}

fn marker(icon: BuiltinIcon, tint: ColorRole) -> Node {
    Node::row()
        .width(24.0)
        .height(24.0)
        .align(Align::Center)
        .justify_content(Distribution::Center)
        .radius(7.0)
        .background_role(ColorRole::Control)
        .child(icon.render(IconSize::S).color_role(tint))
}

enum Part {
    Card,
    Close,
    Action(u64),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notifications::Toast;
    use crate::{GestureDetector, Point, PointerEvent, PointerPhase, input::gesture_action};

    #[test]
    fn the_gesture_detector_dismisses_a_banner_after_a_horizontal_pan() {
        let viewport = ToastViewport::new(GlobalId::new(400), 401);
        let mut queue = ToastQueue::default();
        queue.upsert(Toast::new(13, "Swipe me"));
        let node = viewport.render(&queue);
        let card = &node.children[0];
        let mut detector = GestureDetector::configured(card.gestures, card.gesture_config.unwrap());
        let mut result = None;
        for (phase, x, y, time) in [
            (PointerPhase::Down, 12.0, 20.0, 20),
            (PointerPhase::Move, 44.0, 22.0, 60),
            (PointerPhase::Up, 100.0, 23.0, 130),
        ] {
            let events =
                detector.pointer(PointerEvent::new(1, phase, Point::new(x, y), time), true);
            for event in events {
                if let Some(action) =
                    gesture_action(card.key, 0, None, &card.gesture_bindings, event)
                {
                    result = viewport.update(&mut queue, &action);
                }
            }
        }
        assert_eq!(
            result,
            Some(ToastEvent::Dismissed {
                id: 13,
                reason: ToastDismissal::Swipe
            })
        );
        assert_eq!(queue.visible().count(), 0);
    }
}
