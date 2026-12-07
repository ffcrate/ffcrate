use super::*;

impl Ui {
    fn choice_key(&mut self, key: Key, response: &mut UiResponse) -> bool {
        use crate::widgets::forms::ChoiceKind;
        let hits = &self.hits[self.layers.focus_floor()..];
        let Some(current) = hits.iter().find(|hit| Some(hit.key) == self.focus) else {
            return false;
        };
        let Some(choice) = current.choice.filter(|choice| choice.group != 0) else {
            return false;
        };
        let key = if current.right_to_left {
            reverse_horizontal_key(key)
        } else {
            key
        };
        if !matches!(
            key,
            Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End
        ) || choice.kind == ChoiceKind::Tab && matches!(key, Key::Up | Key::Down)
        {
            return false;
        }
        let choices: Vec<_> = hits
            .iter()
            .filter(|hit| {
                hit.choice
                    .is_some_and(|option| option.group == choice.group)
            })
            .collect();
        let Some(index) = choices.iter().position(|hit| hit.key == current.key) else {
            return false;
        };
        let next = match key {
            Key::Home => 0,
            Key::End => choices.len() - 1,
            Key::Left | Key::Up => (index + choices.len() - 1) % choices.len(),
            _ => (index + 1) % choices.len(),
        };
        let next = choices[next];
        self.focus = Some(next.key);
        let kind = if next.item.is_some() {
            ActionKind::ItemPress
        } else {
            ActionKind::Press
        };
        let mut action = Action::new(next.key, next.action, kind);
        action.item = next.item;
        response.actions.push(action);
        response.redraw = true;
        self.reveal_focused_tab();
        true
    }

    pub(super) fn reveal_focused_tab(&mut self) {
        let Some(tab) = self.hits.iter().find(|hit| {
            Some(hit.key) == self.focus && matches!(hit.semantic, crate::Semantic::Tab { .. })
        }) else {
            return;
        };
        if let Some(strip) = tab.scroll
            && self
                .hits
                .iter()
                .any(|hit| hit.key == strip && hit.semantic == crate::Semantic::TabList)
        {
            let available = tab.clip;
            let difference = if tab.area.x < available.x {
                tab.area.x - available.x
            } else {
                (tab.area.x + tab.area.width - available.x - available.width).max(0.0)
            };
            if difference != 0.0 {
                self.scroll_by(strip, Point::new(difference, 0.0));
            }
        }
    }

    pub(super) fn key_event(&mut self, key: Key, modifiers: Modifiers, response: &mut UiResponse) {
        if self.select_key(key, modifiers, response) {
            return;
        }
        if !modifiers.shortcut
            && let Some(hit) = self.hits[self.layers.focus_floor()..]
                .iter()
                .find(|hit| Some(hit.key) == self.focus && hit.drawing.is_some())
        {
            let name = match key {
                Key::Left => Some("ArrowLeft"),
                Key::Right => Some("ArrowRight"),
                Key::Up => Some("ArrowUp"),
                Key::Down => Some("ArrowDown"),
                Key::Home => Some("Home"),
                Key::End => Some("End"),
                Key::Enter => Some("Enter"),
                Key::Space => Some(" "),
                Key::Escape => Some("Escape"),
                _ => None,
            };
            if let Some(name) = name {
                let mut action = Action::new(hit.key, hit.action, ActionKind::Key);
                action.value = name.into();
                response.actions.push(action);
                return;
            }
        }
        if !modifiers.shortcut
            && let Some(hit) = self.hits[self.layers.focus_floor()..].iter().find(|hit| {
                Some(hit.key) == self.focus
                    && matches!(hit.semantic, crate::Semantic::CalendarDay { .. })
            })
        {
            let key = if hit.right_to_left {
                reverse_horizontal_key(key)
            } else {
                key
            };
            let name = match key {
                Key::Left => Some("ArrowLeft"),
                Key::Right => Some("ArrowRight"),
                Key::Up => Some("ArrowUp"),
                Key::Down => Some("ArrowDown"),
                Key::Home => Some("Home"),
                Key::End => Some("End"),
                Key::PageUp => Some("PageUp"),
                Key::PageDown => Some("PageDown"),
                _ => None,
            };
            if let Some(name) = name {
                let mut action = Action::new(hit.key, hit.action, ActionKind::Key);
                action.value = name.into();
                response.actions.push(action);
                return;
            }
        }
        if key == Key::Tab {
            let keys: Vec<u64> = self.hits[self.layers.focus_floor()..]
                .iter()
                .filter(|hit| hit.tabbable())
                .map(|hit| hit.key)
                .collect();
            if !keys.is_empty() {
                let found = keys.iter().position(|key| Some(*key) == self.focus);
                let next = match (found, modifiers.shift) {
                    (None, false) => 0,
                    (None, true) => keys.len() - 1,
                    (Some(index), false) => (index + 1) % keys.len(),
                    (Some(index), true) => (index + keys.len() - 1) % keys.len(),
                };
                self.focus = Some(keys[next]);
                self.reveal_focused_tab();
                if let Some((hit, edit)) = self
                    .focused_edit()
                    .and_then(|hit| self.edits.get(&hit.key).map(|edit| (hit, edit)))
                {
                    selected(&hit, edit, response);
                }
                response.redraw = true;
            }
            return;
        }
        if !modifiers.shortcut && self.choice_key(key, response) {
            return;
        }
        if let Some(hit) = self.hits[self.layers.focus_floor()..].iter().find(|hit| {
            self.focus == Some(hit.key)
                && hit.focusable
                && matches!(
                    hit.kind,
                    NodeKind::ScrollView | NodeKind::FlashList | NodeKind::VirtualRows
                )
        }) {
            if modifiers.shortcut {
                let action = match key {
                    Key::C => hit.text_shortcuts.0,
                    Key::A => hit.text_shortcuts.1,
                    _ => 0,
                };
                if action != 0 {
                    response
                        .actions
                        .push(Action::new(hit.key, action, ActionKind::Press));
                    return;
                }
            }
            let viewport = match hit.scroll_axis {
                Axis::Horizontal => hit.area.width,
                Axis::Vertical => hit.area.height,
            };
            let key = if hit.right_to_left && hit.scroll_axis == Axis::Horizontal {
                reverse_horizontal_key(key)
            } else {
                key
            };
            let delta = match key {
                Key::Up | Key::Left => -32.0,
                Key::Down | Key::Right => 32.0,
                Key::Home => -hit.max_scroll,
                Key::End => hit.max_scroll,
                Key::Space if modifiers.shift => -viewport,
                Key::Space => viewport,
                _ => return,
            };
            response.redraw = self.scroll_by(hit.key, Point::new(0.0, delta));
            return;
        }
        if let Some(hit) = self.focused_edit() {
            let edit = self.edits.get_mut(&hit.key).unwrap();
            let before = (edit.caret, edit.anchor);
            let mut modified = false;
            if modifiers.shortcut {
                match key {
                    Key::A => {
                        edit.step(0, false);
                        edit.step(edit.text.len(), true);
                    }
                    Key::C | Key::X if !hit.masked_input => {
                        if !edit.selection().is_empty() {
                            let (text, rich) = edit.copy();
                            response.clipboard = Some(text);
                            response.rich_clipboard = rich;
                            if key == Key::X && !hit.read_only {
                                edit.replace("");
                                modified = true;
                            }
                        }
                    }
                    Key::V if !hit.read_only => response.request_paste = true,
                    Key::Z if !hit.read_only && modifiers.shift => {
                        modified = edit.apply(RichCommand::Redo)
                    }
                    Key::Z if !hit.read_only => modified = edit.apply(RichCommand::Undo),
                    Key::Y if !hit.read_only => modified = edit.apply(RichCommand::Redo),
                    _ => {}
                }
            } else {
                let key = if !hit.masked_input
                    && edit.document().is_none()
                    && paragraph_rtl(&edit.text, edit.caret, hit.right_to_left)
                {
                    reverse_horizontal_key(key)
                } else {
                    key
                };
                match key {
                    Key::Left => edit.step(
                        if !modifiers.shift && !edit.selection().is_empty() {
                            edit.selection().start
                        } else {
                            edit.left(edit.caret)
                        },
                        modifiers.shift,
                    ),
                    Key::Right => edit.step(
                        if !modifiers.shift && !edit.selection().is_empty() {
                            edit.selection().end
                        } else {
                            edit.right(edit.caret)
                        },
                        modifiers.shift,
                    ),
                    Key::Home => edit.step(
                        edit.text[..edit.caret]
                            .rfind('\n')
                            .map_or(0, |index| index + 1),
                        modifiers.shift,
                    ),
                    Key::End => edit.step(
                        edit.text[edit.caret..]
                            .find('\n')
                            .map_or(edit.text.len(), |index| edit.caret + index),
                        modifiers.shift,
                    ),
                    Key::Up | Key::Down => {
                        if let Some((line, x)) =
                            hit.lines
                                .iter()
                                .enumerate()
                                .rev()
                                .find_map(|(line, marks)| {
                                    marks
                                        .positions
                                        .iter()
                                        .find(|(index, _)| *index == edit.caret)
                                        .map(|(_, x)| (line, *x))
                                })
                        {
                            let next = if key == Key::Up {
                                line.checked_sub(1)
                            } else {
                                Some(line + 1)
                            };
                            if let Some(marks) = next.and_then(|next| hit.lines.get(next))
                                && let Some((position, _)) = marks
                                    .positions
                                    .iter()
                                    .min_by(|a, b| ((a.1 - x).abs()).total_cmp(&((b.1 - x).abs())))
                            {
                                edit.step(*position, modifiers.shift);
                            }
                        }
                    }
                    Key::Backspace | Key::Delete if !hit.read_only => {
                        modified = edit.erase(key == Key::Backspace);
                    }
                    Key::Enter if hit.kind == NodeKind::TextArea && !hit.read_only => {
                        edit.replace("\n");
                        modified = true;
                    }
                    Key::Enter if hit.action != 0 => {
                        let mut action = Action::new(hit.key, hit.action, ActionKind::Submit);
                        action.value = edit
                            .document()
                            .map_or_else(|| edit.text.clone(), RichDocument::plain_text);
                        action.rich = edit.change();
                        response.actions.push(action);
                    }
                    Key::Escape => self.focus = None,
                    _ => {}
                }
            }
            if modified {
                self.editor_changed(&hit, response);
            } else if before != (edit.caret, edit.anchor) {
                selected(&hit, edit, response);
            }
            response.redraw = true;
        } else if matches!(key, Key::Enter | Key::Space)
            && let Some(hit) = self
                .hits
                .iter()
                .find(|hit| Some(hit.key) == self.focus && hit.kind == NodeKind::Pressable)
        {
            if hit.ripple && !self.visuals.animations.reduced {
                self.ripples.insert(
                    hit.key,
                    Ripple {
                        origin: Point::new(hit.area.width / 2.0, hit.area.height / 2.0),
                        started: self.now,
                    },
                );
                response.redraw = true;
            }
            response.window_control = hit.window_control;
            if hit.action != 0 {
                let kind = if hit.item.is_some() {
                    ActionKind::ItemPress
                } else {
                    ActionKind::Press
                };
                let mut action = Action::new(hit.key, hit.action, kind);
                action.item = hit.item;
                let bounds = hit.area.intersection(hit.clip);
                action.target_bounds = bounds.visible().then_some(bounds);
                if let Some(url) = &hit.link {
                    action.value.clone_from(url);
                }
                response.actions.push(action);
            } else {
                super::open_unhandled_link(hit, response);
            }
        }
    }
}
