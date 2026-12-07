use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

use crate::{
    Action, ActionKind, Align, Button, ButtonVariant, ColorRole, Edges, GlobalId, Model, Node,
    NodeKind, Popup, ScrollEdgeFade, Semantic, WindowCommand, classes,
};

/// An option's ID and text remain stable when its visual content changes.
pub struct SelectOption {
    id: u64,
    label: String,
    search: String,
    group: String,
    content: Option<Node>,
    height: f32,
    enabled: bool,
}

impl SelectOption {
    pub fn new(id: u64, label: impl Into<String>) -> Self {
        let label = label.into();
        Self {
            id,
            search: label.to_lowercase(),
            label,
            group: String::new(),
            content: None,
            height: 38.0,
            enabled: true,
        }
    }

    /// Give this row application-defined content such as icons, badges or a subtitle.
    /// The row itself handles activation. Its content is presentational.
    pub fn content(mut self, node: impl Into<Node>) -> Self {
        self.content = Some(node.into());
        self
    }

    /// Adjacent options with the same group share a heading.
    pub fn group(mut self, caption: impl Into<String>) -> Self {
        self.group = caption.into();
        self
    }

    pub fn keywords(mut self, terms: &str) -> Self {
        self.search.push(' ');
        self.search.push_str(&terms.to_lowercase());
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        if height.is_finite() {
            self.height = height.max(24.0);
        }
        self
    }
}

/// Application-owned value and interaction state for a single or multiple select.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectState {
    selected: Vec<u64>,
    query: String,
    active: Option<u64>,
    open: bool,
}

impl SelectState {
    pub fn selected(&self) -> &[u64] {
        &self.selected
    }

    pub fn set_selected(&mut self, ids: impl IntoIterator<Item = u64>) {
        self.selected.clear();
        for id in ids {
            if !self.selected.contains(&id) {
                self.selected.push(id);
            }
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn close(&mut self) {
        self.open = false;
        self.active = None;
        self.query.clear();
    }

    /// Load the state from a Scene model, scoped to an instance in one window.
    pub fn load(model: &Model, window: u64, key: u64) -> Self {
        let mut state = Self {
            query: model.get(&state_key(window, key, "query")).into(),
            active: model.get(&state_key(window, key, "active")).parse().ok(),
            open: model.get(&state_key(window, key, "open")) == "true",
            ..Self::default()
        };
        state.set_selected(
            model
                .get(&state_key(window, key, "selected"))
                .split(',')
                .filter_map(|id| id.parse().ok()),
        );
        state
    }

    pub fn store(&self, model: &mut Model, window: u64, key: u64) {
        model.set(
            state_key(window, key, "selected"),
            self.selected
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(","),
        );
        model.set(state_key(window, key, "query"), &self.query);
        model.set(
            state_key(window, key, "active"),
            self.active.map_or_else(String::new, |id| id.to_string()),
        );
        model.set(
            state_key(window, key, "open"),
            if self.open { "true" } else { "" },
        );
    }
}

fn state_key(window: u64, key: u64, field: &str) -> String {
    format!("select:{window}:{key}:{field}")
}

/// A selector backed by the shared layer host. Keys and the action ID must be
/// stable within the window. Each option ID must be unique within this select.
pub struct Select<'a> {
    key: u64,
    action: u64,
    label: String,
    placeholder: String,
    options: &'a [SelectOption],
    multiple: bool,
    searchable: bool,
    enabled: bool,
    clearable: bool,
    counter: bool,
    popup_width: f32,
    max_list_height: f32,
    trigger: Option<Node>,
    selected_content: Option<Node>,
    search_field: Option<Node>,
    empty_content: Option<Node>,
}

impl<'a> Select<'a> {
    pub fn new(
        key: u64,
        action: u64,
        label: impl Into<String>,
        options: &'a [SelectOption],
    ) -> Self {
        assert!(
            key != 0 && action != 0,
            "Select requires a nonzero key and action"
        );
        Self {
            key,
            action,
            label: label.into(),
            placeholder: "Select an option".into(),
            options,
            multiple: false,
            searchable: false,
            enabled: true,
            clearable: false,
            counter: false,
            popup_width: 312.0,
            max_list_height: 236.0,
            trigger: None,
            selected_content: None,
            search_field: None,
            empty_content: None,
        }
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn multiple(mut self, enabled: bool) -> Self {
        self.multiple = enabled;
        self
    }

    pub fn searchable(mut self, enabled: bool) -> Self {
        self.searchable = enabled;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn clearable(mut self, enabled: bool) -> Self {
        self.clearable = enabled;
        self
    }

    pub fn counter(mut self, enabled: bool) -> Self {
        self.counter = enabled;
        self
    }

    pub fn popup_width(mut self, width: f32) -> Self {
        if width.is_finite() {
            self.popup_width = width.max(96.0);
        }
        self
    }

    pub fn max_list_height(mut self, height: f32) -> Self {
        if height.is_finite() {
            self.max_list_height = height.max(38.0);
        }
        self
    }

    /// Replace the control with a configured `Node::pressable` or `Button`.
    /// Select supplies its key, action, accessible name and keyboard behavior.
    pub fn trigger(mut self, node: impl Into<Node>) -> Self {
        let node = node.into();
        assert_eq!(
            node.kind(),
            NodeKind::Pressable,
            "Select trigger must be pressable"
        );
        self.trigger = Some(node);
        self
    }

    /// Replace the selected-value content inside the default trigger.
    pub fn selected_content(mut self, node: impl Into<Node>) -> Self {
        self.selected_content = Some(node.into());
        self
    }

    /// Enable search and configure its input. Select supplies its value and events.
    pub fn search_field(mut self, input: Node) -> Self {
        assert_eq!(
            input.kind(),
            NodeKind::Input,
            "Select search must be a single-line input"
        );
        self.search_field = Some(input);
        self.searchable = true;
        self
    }

    pub fn empty_content(mut self, node: impl Into<Node>) -> Self {
        self.empty_content = Some(node.into());
        self
    }

    pub fn render(&self, state: &SelectState) -> Node {
        let open = self.enabled && state.open;
        let visible = if open {
            self.matches(state)
        } else {
            Vec::new()
        };
        let active = if open {
            self.active_option(state, &visible)
        } else {
            None
        };
        let caption = self.caption(state);
        let mut trigger = self
            .trigger
            .clone()
            .unwrap_or_else(|| self.default_trigger(state, &caption));
        trigger.accessible_name = format!("{}: {caption}", self.label);
        trigger = trigger
            .key(self.key)
            .action(self.action)
            .flex(1.0)
            .enabled(self.enabled)
            .semantic(Semantic::SelectTrigger {
                list: self.list_key(),
                active: active.map(|id| self.option_key(id)),
                open,
                searchable: self.searchable,
            });
        let mut controls = Node::row().gap(4.0).align(Align::Center).child(trigger);
        if self.clearable && !state.selected.is_empty() {
            controls = controls.child(Node::from(
                Button::icon(
                    self.clear_key(),
                    self.action,
                    format!("Clear {}", self.label),
                    crate::BuiltinIcon::Close,
                )
                .variant(ButtonVariant::Ghost)
                .enabled(self.enabled),
            ));
        }
        let mut field = Node::column()
            .gap(5.0)
            .child(
                Node::label()
                    .text(&self.label)
                    .font_size(13.0)
                    .bold(true)
                    .color_role(ColorRole::Text),
            )
            .child(controls);
        if open {
            field = field.child(
                Popup::new(
                    GlobalId::new(self.popup_key()),
                    self.key,
                    self.popup(state, &visible, active),
                )
                .on_dismiss(self.action)
                .pass_through_on_outside(true),
            );
        }
        field
    }

    /// Apply an action in the application's normal update function. Read the
    /// resulting selected IDs from `state` before saving or committing them.
    pub fn update(
        &self,
        state: &mut SelectState,
        action: &Action,
        commands: &mut Vec<WindowCommand>,
    ) -> bool {
        if !self.enabled || action.id != self.action {
            return false;
        }
        let target = action.target;
        match action.kind {
            ActionKind::Press if target == self.key => {
                if state.open {
                    state.close();
                } else {
                    self.open(state, false, action.window, commands);
                }
            }
            ActionKind::Press if target == self.clear_key() && self.clearable => {
                state.selected.clear();
                state.close();
                focus(commands, action.window, self.key);
            }
            ActionKind::Press if target == self.popup_key() && state.open => {
                state.close();
                if action.value != "outside" {
                    focus(commands, action.window, self.key);
                }
            }
            ActionKind::Change if target == self.search_key() && state.open && self.searchable => {
                state.query.clone_from(&action.value);
                state.active = self
                    .matches(state)
                    .iter()
                    .find(|option| option.enabled)
                    .map(|option| option.id);
            }
            ActionKind::ItemPress if state.open => {
                let Some(id) = action.item.filter(|id| target == self.option_key(*id)) else {
                    return false;
                };
                if self
                    .matches(state)
                    .iter()
                    .any(|option| option.id == id && option.enabled)
                {
                    self.pick(state, id, action.window, commands);
                }
            }
            ActionKind::Key
                if target == self.key || (target == self.search_key() && state.open) =>
            {
                return self.navigate(state, action, commands);
            }
            _ => return false,
        }
        true
    }

    fn navigate(
        &self,
        state: &mut SelectState,
        action: &Action,
        commands: &mut Vec<WindowCommand>,
    ) -> bool {
        let key = action.value.as_str();
        if key == "Tab" && state.open {
            state.close();
            return true;
        }
        if !state.open {
            if matches!(key, "ArrowDown" | "ArrowUp") {
                self.open(state, key == "ArrowUp", action.window, commands);
                return true;
            }
            return false;
        }
        let matching = self.matches(state);
        let active = self.active_option(state, &matching);
        let enabled: Vec<_> = matching
            .iter()
            .filter(|option| option.enabled)
            .map(|option| option.id)
            .collect();
        let current = active
            .and_then(|id| enabled.iter().position(|option| *option == id))
            .unwrap_or(0);
        state.active = match key {
            "ArrowUp" => enabled.get(current.saturating_sub(1)).copied(),
            "ArrowDown" => enabled
                .get((current + 1).min(enabled.len().saturating_sub(1)))
                .copied(),
            "Home" => enabled.first().copied(),
            "End" => enabled.last().copied(),
            "Enter" => {
                if let Some(id) = active {
                    self.pick(state, id, action.window, commands);
                }
                return true;
            }
            _ => return false,
        };
        true
    }

    fn open(
        &self,
        state: &mut SelectState,
        last: bool,
        window: u64,
        commands: &mut Vec<WindowCommand>,
    ) {
        state.open = true;
        state.query.clear();
        state.active = if last {
            self.options
                .iter()
                .rev()
                .find(|option| option.enabled)
                .map(|option| option.id)
        } else {
            None
        };
        if self.searchable {
            focus(commands, window, self.search_key());
        }
    }

    fn pick(
        &self,
        state: &mut SelectState,
        id: u64,
        window: u64,
        commands: &mut Vec<WindowCommand>,
    ) {
        if self.multiple {
            if let Some(index) = state.selected.iter().position(|selected| *selected == id) {
                state.selected.remove(index);
            } else {
                state.selected.push(id);
            }
            state.active = Some(id);
            focus(
                commands,
                window,
                if self.searchable {
                    self.search_key()
                } else {
                    self.key
                },
            );
        } else {
            state.set_selected([id]);
            state.close();
            focus(commands, window, self.key);
        }
    }

    fn matches(&self, state: &SelectState) -> Vec<&SelectOption> {
        let query = if self.searchable {
            state.query.to_lowercase()
        } else {
            String::new()
        };
        self.options
            .iter()
            .filter(|option| {
                query
                    .split_whitespace()
                    .all(|term| option.search.contains(term))
            })
            .collect()
    }

    fn active_option(&self, state: &SelectState, visible: &[&SelectOption]) -> Option<u64> {
        visible
            .iter()
            .copied()
            .find(|option| option.enabled && Some(option.id) == state.active)
            .or_else(|| {
                visible
                    .iter()
                    .copied()
                    .find(|option| option.enabled && self.is_selected(state, option.id))
            })
            .or_else(|| visible.iter().copied().find(|option| option.enabled))
            .map(|option| option.id)
    }

    fn is_selected(&self, state: &SelectState, id: u64) -> bool {
        if self.multiple {
            state.selected.contains(&id)
        } else {
            state.selected.first() == Some(&id)
        }
    }

    fn caption(&self, state: &SelectState) -> String {
        let Some(first) = state.selected.first() else {
            return self.placeholder.clone();
        };
        let text = self
            .options
            .iter()
            .find(|option| option.id == *first)
            .map_or_else(|| first.to_string(), |option| option.label.clone());
        if self.multiple && state.selected.len() > 1 {
            format!("{text} +{}", state.selected.len() - 1)
        } else {
            text
        }
    }

    fn default_trigger(&self, state: &SelectState, caption: &str) -> Node {
        let value = self
            .selected_content
            .clone()
            .filter(|_| !state.selected.is_empty())
            .unwrap_or_else(|| {
                Node::label().text(caption).font_size(13.0).color_role(
                    if state.selected.is_empty() {
                        ColorRole::Muted
                    } else {
                        ColorRole::Text
                    },
                )
            });
        Node::pressable()
            .height(38.0)
            .gap(8.0)
            .padding_xy(10.0, 0.0)
            .radius(7.0)
            .border_role(if state.open {
                ColorRole::Focus
            } else {
                ColorRole::Border
            })
            .classes(classes!("bg-field hover:bg-control"))
            .child(value)
            .child(Node::spacer().flex(1.0))
            .children(
                (self.counter && self.multiple && !state.selected.is_empty()).then(|| {
                    Node::label()
                        .text(state.selected.len().to_string())
                        .font_size(11.0)
                        .bold(true)
                        .color_role(ColorRole::Accent)
                        .background_role(ColorRole::AccentSoft)
                        .radius(5.0)
                        .padding_xy(5.0, 2.0)
                }),
            )
            .child(
                Node::from(if state.open {
                    crate::BuiltinIcon::ChevronUp
                } else {
                    crate::BuiltinIcon::ChevronDown
                })
                .color_role(ColorRole::Secondary),
            )
    }

    fn popup(&self, state: &SelectState, visible: &[&SelectOption], active: Option<u64>) -> Node {
        let mut panel = Node::column()
            .width(self.popup_width)
            .flex(1.0)
            .gap(6.0)
            .radius(10.0)
            .border_role(ColorRole::Border)
            .background_role(ColorRole::Surface);
        panel.clip_contents = true;
        if self.searchable {
            let mut input = self.search_field.clone().unwrap_or_else(|| {
                Node::input()
                    .height(36.0)
                    .padding_xy(10.0, 5.0)
                    .radius(6.0)
                    .placeholder("Search options")
                    .font_size(13.0)
                    .background_role(ColorRole::Field)
                    .border_role(ColorRole::Border)
            });
            if input.accessible_name.is_empty() {
                input.accessible_name = format!("Search {}", self.label);
            }
            input.document = None;
            input.input_options = Some(Default::default());
            panel = panel.child(
                Node::column()
                    .padding_edges(Edges {
                        top: 7.0,
                        right: 7.0,
                        bottom: 0.0,
                        left: 7.0,
                    })
                    .child(
                        input
                            .key(self.search_key())
                            .action(self.action)
                            .enabled(true)
                            .text(&state.query)
                            .semantic(Semantic::SelectSearch {
                                trigger: self.key,
                                list: self.list_key(),
                                active: active.map(|id| self.option_key(id)),
                            }),
                    ),
            );
        }
        let padding = Edges {
            top: if self.searchable { 0.0 } else { 7.0 },
            right: 7.0,
            bottom: 7.0,
            left: 7.0,
        };
        let mut list = Node::scroll_view()
            .key(self.list_key())
            .gap(2.0)
            .scroll_edge_fade(ScrollEdgeFade::new(12.0).color_role(ColorRole::Surface))
            .semantic(Semantic::ListBox {
                multiple: self.multiple,
            })
            .accessible_name(format!("{} options", self.label));
        let mut last_group = "";
        let mut height = 0.0;
        for option in visible {
            if option.group != last_group && !option.group.is_empty() {
                list = list.child(
                    Node::label()
                        .text(&option.group)
                        .font_size(11.0)
                        .bold(true)
                        .color_role(ColorRole::Secondary)
                        .height(23.0)
                        .padding_xy(8.0, 3.0)
                        .semantic(Semantic::Presentation),
                );
                height += 25.0;
            }
            last_group = &option.group;
            let selected = self.is_selected(state, option.id);
            let focused = active == Some(option.id);
            list = list.child(self.row(option, selected, focused));
            height += option.height + 2.0;
        }
        if visible.is_empty() {
            let empty = self.empty_content.clone().unwrap_or_else(|| {
                Node::label()
                    .text("No matching options")
                    .font_size(13.0)
                    .color_role(ColorRole::Secondary)
                    .padding(8.0)
            });
            return panel.child(list.height(0.0)).child(
                Node::column()
                    .padding_edges(padding)
                    .semantic(Semantic::Status)
                    .child(empty),
            );
        }
        panel.child(
            list.content_padding(padding)
                .height((height - 2.0).min(self.max_list_height) + padding.y()),
        )
    }

    fn row(&self, option: &SelectOption, selected: bool, active: bool) -> Node {
        let content = option.content.clone().unwrap_or_else(|| {
            Node::label()
                .text(&option.label)
                .font_size(13.0)
                .color_role(ColorRole::Text)
        });
        let mut row = Node::pressable()
            .key(self.option_key(option.id))
            .action(self.action)
            .action_item(option.id)
            .accessible_name(&option.label)
            .semantic(Semantic::ListOption { selected, active })
            .enabled(option.enabled)
            .height(option.height)
            .padding_xy(8.0, 0.0)
            .gap(7.0)
            .radius(6.0)
            .classes(classes!("hover:bg-control-hover"))
            .child(content)
            .child(Node::spacer().flex(1.0));
        if selected {
            row = row
                .background_role(ColorRole::Selection)
                .child(Node::from(crate::BuiltinIcon::Check).color_role(ColorRole::Accent));
        }
        if active {
            row = row.border_role(ColorRole::Focus);
        }
        if !option.enabled {
            row = row.opacity(0.5);
        }
        row
    }

    fn part_key(&self, salt: u64) -> u64 {
        (self.key.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(13) ^ salt).max(1)
    }
    fn list_key(&self) -> u64 {
        self.part_key(0x6de9_6302_4d6d_6381)
    }
    fn search_key(&self) -> u64 {
        self.part_key(0x944c_71f0_9811_0045)
    }
    fn popup_key(&self) -> u64 {
        self.part_key(0xf8d1_00de_3c1a_3667)
    }
    fn clear_key(&self) -> u64 {
        self.part_key(0xb842_e580_9b93_eeae)
    }
    fn option_key(&self, id: u64) -> u64 {
        self.part_key(id.wrapping_mul(0x517c_c1b7_2722_0a95) ^ 0xe3e7_a14c_bbc0_e641)
    }
}

fn focus(commands: &mut Vec<WindowCommand>, window: u64, target: u64) {
    commands.push(WindowCommand::FocusWidget {
        window,
        target,
        select_all: false,
    });
}
