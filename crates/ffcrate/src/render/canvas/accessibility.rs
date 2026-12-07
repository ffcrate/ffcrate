use alloc::string::{String, ToString};

use crate::{Action, ActionKind, Key, Modifiers, Node, NodeKind, Point, Rect, Semantic};

use super::{Event, Ui, UiResponse};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum AccessibleRole {
    Group = 1,
    Text,
    Heading,
    Button,
    Link,
    CheckBox,
    Radio,
    Switch,
    Tab,
    TextField,
    TextArea,
    Password,
    Image,
    Progress,
    Scroll,
    List,
    ListItem,
    Table,
    Row,
    ColumnHeader,
    Cell,
    Dialog,
    ComboBox,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AccessibleNode {
    pub id: u64,
    pub parent: u64,
    pub role: AccessibleRole,
    pub name: String,
    pub value: String,
    pub frame: Rect,
    pub enabled: bool,
    pub focusable: bool,
    pub focused: bool,
    pub selected: bool,
    pub checked: Option<crate::CheckState>,
    pub activatable: bool,
    pub editable: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AccessibilityAction {
    Focus,
    Activate,
    SetValue(String),
    ScrollForward,
    ScrollBackward,
}

fn role(node: &Node) -> Option<AccessibleRole> {
    use crate::widgets::forms::ChoiceKind;
    use AccessibleRole as R;
    if node.semantic == Semantic::Presentation {
        return None;
    }
    if let Some(choice) = node.choice {
        return Some(match choice.kind {
            ChoiceKind::Checkbox => R::CheckBox,
            ChoiceKind::Radio => R::Radio,
            ChoiceKind::Switch => R::Switch,
            ChoiceKind::Tab => R::Tab,
        });
    }
    if node
        .layer
        .as_ref()
        .is_some_and(|layer| layer.kind == crate::widgets::layers::LayerKind::Dialog)
    {
        return Some(R::Dialog);
    }
    match (node.kind, node.semantic) {
        (_, Semantic::Heading(_))
            if matches!(node.children.as_slice(), [trigger]
                if matches!(trigger.semantic, Semantic::DisclosureTrigger { .. })) =>
        {
            // The DOM needs a heading around its button. Native accessibility
            // exposes the button directly so a heading cannot hide its action.
            None
        }
        (_, Semantic::Heading(_)) => Some(R::Heading),
        (_, Semantic::Link | Semantic::AppLink) => Some(R::Link),
        (_, Semantic::Tab { .. }) => Some(R::Tab),
        (_, Semantic::SelectTrigger { .. } | Semantic::PickerTrigger { .. }) => Some(R::ComboBox),
        (_, Semantic::List | Semantic::ListBox { .. }) => Some(R::List),
        (_, Semantic::ListItem | Semantic::ListOption { .. }) => Some(R::ListItem),
        (_, Semantic::Table | Semantic::CalendarGrid) => Some(R::Table),
        (_, Semantic::TableRow | Semantic::CalendarRow) => Some(R::Row),
        (_, Semantic::ColumnHeader(_) | Semantic::CalendarWeekday) => Some(R::ColumnHeader),
        (_, Semantic::TableCell | Semantic::CalendarCell { .. }) => Some(R::Cell),
        (NodeKind::Input, _) if node.masked_input() => Some(R::Password),
        (NodeKind::Input, _) => Some(R::TextField),
        (NodeKind::TextArea, _) => Some(R::TextArea),
        (NodeKind::Text, _) if !node.text.is_empty() || node.document.is_some() => Some(R::Text),
        (NodeKind::Pressable, _) => Some(R::Button),
        (NodeKind::Progress | NodeKind::ProgressRing, _) => Some(R::Progress),
        (NodeKind::ScrollView | NodeKind::FlashList | NodeKind::VirtualRows, _) => Some(R::Scroll),
        (NodeKind::Image | NodeKind::Icon | NodeKind::Vector, _)
            if !node.accessible_name.is_empty() =>
        {
            Some(R::Image)
        }
        (
            _,
            Semantic::Group
            | Semantic::Navigation
            | Semantic::Form
            | Semantic::TabList
            | Semantic::RadioGroup
            | Semantic::Section
            | Semantic::Main
            | Semantic::Header
            | Semantic::Aside
            | Semantic::Footer,
        ) => Some(R::Group),
        (NodeKind::Container | NodeKind::Stack, _) if !node.accessible_name.is_empty() => {
            Some(R::Group)
        }
        _ => None,
    }
}

fn label(node: &Node, output: &mut String) {
    if output.len() >= 512 || node.inert || node.semantic == Semantic::Presentation {
        return;
    }
    if node.kind == NodeKind::Text && !node.text.trim().is_empty() {
        if !output.is_empty() {
            output.push(' ');
        }
        output.push_str(&node.text);
    }
    for child in &node.children {
        label(child, output);
    }
}

impl Ui {
    /// Snapshot of the rendered semantic hierarchy in window coordinates.
    pub fn accessibility_tree(&self) -> &[AccessibleNode] {
        &self.accessibility
    }

    pub fn component_bounds(&self, key: u64) -> Option<Rect> {
        self.component_frames.get(&key).copied()
    }

    #[cfg(all(
        feature = "desktop",
        any(target_os = "macos", target_os = "ios", target_os = "android", windows)
    ))]
    pub(crate) fn video_frames(&self) -> impl Iterator<Item = (u64, Rect, Rect)> + '_ {
        self.video_frames
            .iter()
            .map(|(&player, &(frame, clip))| (player, frame, clip))
    }

    pub(super) fn project_accessibility(&mut self, node: &Node, id: u64, frame: Rect) {
        if node.key != 0 && frame.visible() {
            self.component_frames.insert(id, frame);
        }
        if self.accessibility_collapsed || !frame.visible() || self.accessibility.len() >= 4096 {
            return;
        }
        let Some(role) = role(node) else { return };
        use AccessibleRole as R;
        let input = matches!(role, R::TextField | R::TextArea | R::Password);
        let activatable = matches!(
            role,
            R::Button | R::Link | R::CheckBox | R::Radio | R::Switch | R::Tab | R::ComboBox
        ) || node.action != 0 && role == R::ListItem;
        let mut name = node.accessible_name.clone();
        if name.is_empty() {
            if input {
                name.clone_from(&node.placeholder);
            } else if let Some(document) = &node.document {
                if matches!(role, R::Text | R::Heading) {
                    name = document.plain_text();
                }
            } else if activatable || matches!(role, R::Heading | R::Text | R::ColumnHeader) {
                name.clone_from(&node.text);
                if name.is_empty() {
                    label(node, &mut name);
                }
            }
        }
        let value = if role == R::Password {
            String::new()
        } else if input && node.input_options.is_some() && node.document.is_none() {
            // Controlled editors can receive a new value before their edit buffer is painted.
            node.text.clone()
        } else if input {
            self.edits
                .get(&id)
                .map_or_else(|| node.text.clone(), |edit| edit.text.clone())
        } else if role == R::Progress {
            node.style
                .progress
                .map(|value| ((value * 100.0 + 0.5) as u16).to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let name = name.chars().take(512).collect();
        let value = value.chars().take(4096).collect();
        self.accessibility.push(AccessibleNode {
            id,
            parent: self.accessibility_parent,
            role,
            name,
            value,
            frame,
            enabled: node.enabled,
            focusable: input || activatable || role == R::Scroll,
            focused: self.focus == Some(id),
            selected: node.selected == Some(true),
            checked: node.choice.map(|choice| choice.state),
            activatable,
            editable: input && !node.input_options.is_some_and(|input| input.read_only),
        });
        self.accessibility_parent = id;
        self.accessibility_collapsed = input || activatable || matches!(role, R::Text | R::Heading);
    }

    /// Dispatch an assistive action through normal focus, editing and scene events.
    pub fn accessibility_action(
        &mut self,
        key: u64,
        action: AccessibilityAction,
    ) -> Option<UiResponse> {
        let node = self
            .accessibility
            .iter()
            .find(|node| node.id == key && node.enabled)?;
        let bounds = node.frame;
        let center = Point::new(
            bounds.x + bounds.width / 2.0,
            bounds.y + bounds.height / 2.0,
        );
        match action {
            AccessibilityAction::Focus if node.focusable => {
                self.focus_widget(key, false).then(|| UiResponse {
                    redraw: true,
                    ..UiResponse::default()
                })
            }
            AccessibilityAction::Activate if node.activatable => {
                if self.focus_widget(key, false) {
                    Some(self.event(Event::Key {
                        key: Key::Enter,
                        modifiers: Modifiers::default(),
                    }))
                } else {
                    let hit = self.hits[self.layers.focus_floor()..]
                        .iter()
                        .find(|hit| hit.key == key)?;
                    if hit.action == 0 {
                        return None;
                    }
                    let mut click = Action::new(key, hit.action, ActionKind::Press);
                    click.position = center;
                    click.item = hit.item;
                    Some(UiResponse {
                        actions: alloc::vec![click],
                        ..UiResponse::default()
                    })
                }
            }
            AccessibilityAction::SetValue(value) if node.editable && value.len() <= 65536 => {
                if !self.focus_widget(key, true) {
                    return None;
                }
                let event = if value.is_empty() {
                    Event::Key {
                        key: Key::Backspace,
                        modifiers: Modifiers::default(),
                    }
                } else {
                    Event::Text(value)
                };
                Some(self.event(event))
            }
            AccessibilityAction::ScrollForward | AccessibilityAction::ScrollBackward
                if node.role == crate::AccessibleRole::Scroll =>
            {
                let delta = if action == AccessibilityAction::ScrollForward {
                    bounds.height
                } else {
                    -bounds.height
                };
                Some(self.event(Event::Wheel {
                    position: center,
                    dx: 0.0,
                    dy: delta,
                }))
            }
            _ => None,
        }
    }
}
