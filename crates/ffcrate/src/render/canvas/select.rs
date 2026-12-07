use alloc::collections::BTreeMap;

use crate::{Action, ActionKind, Canvas, Key, Modifiers, Node, Semantic, Size, layout};

use super::{Ui, UiResponse};

impl Ui {
    pub(super) fn select_key(
        &mut self,
        key: Key,
        modifiers: Modifiers,
        response: &mut UiResponse,
    ) -> bool {
        if modifiers.shortcut {
            return false;
        }
        let Some(hit) = self.hits[self.layers.focus_floor()..]
            .iter()
            .find(|hit| Some(hit.key) == self.focus)
        else {
            return false;
        };
        let (trigger, open, editing) = match hit.semantic {
            Semantic::SelectTrigger { open, .. } => (hit.key, open, false),
            Semantic::SelectSearch { trigger, .. } => (trigger, true, true),
            _ => return false,
        };
        let name = match key {
            Key::Up => "ArrowUp",
            Key::Down => "ArrowDown",
            Key::Home if open && !editing => "Home",
            Key::End if open && !editing => "End",
            Key::Enter if open => "Enter",
            Key::Space if open && !editing => "Enter",
            Key::Tab if open => {
                self.focus = Some(trigger);
                "Tab"
            }
            _ => return false,
        };
        let mut action = Action::new(hit.key, hit.action, ActionKind::Key);
        action.value = name.into();
        response.actions.push(action);
        response.redraw = true;
        key != Key::Tab
    }
}

pub(super) fn reveal_active(
    node: &Node,
    key: u64,
    width: f32,
    viewport: f32,
    offset: &mut f32,
    previous: &mut BTreeMap<u64, (u64, usize)>,
    canvas: &mut dyn Canvas,
) {
    let Some((index, active)) = node
        .children
        .iter()
        .enumerate()
        .find(|(_, child)| matches!(child.semantic, Semantic::ListOption { active: true, .. }))
    else {
        previous.remove(&key);
        return;
    };
    if previous.insert(key, (active.key, index)) == Some((active.key, index)) {
        return;
    }
    let available = Size::new(width, layout::UNBOUNDED);
    let top = node.content_padding.top
        + node.style.row_gap() * index as f32
        + node.children[..index]
            .iter()
            .map(|child| layout::measure(child, available, canvas).height)
            .sum::<f32>();
    let height = layout::measure(active, available, canvas)
        .height
        .min(viewport);
    *offset = offset.clamp((top + height - viewport).max(0.0), top);
}
