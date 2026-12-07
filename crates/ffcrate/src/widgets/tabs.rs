use alloc::{string::String, vec::Vec};

use crate::{
    Basis, Button, ButtonSize, ButtonVariant, ColorRole, Direction, Edges, Node, Semantic, classes,
    widgets::forms::{Choice, ChoiceKind, group_choices},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabsWidth {
    /// Share the available width equally.
    #[default]
    Fixed,
    /// Size tabs by their content and allow horizontal scrolling.
    Scroll,
}

pub struct Tab {
    key: u64,
    panel: u64,
    value: u64,
    label: String,
    content: Node,
    icon: Option<Node>,
    enabled: bool,
}

impl Tab {
    pub fn new(
        key: u64,
        panel: u64,
        value: u64,
        label: impl Into<String>,
        content: impl Into<Node>,
    ) -> Self {
        assert!(
            key != 0 && panel != 0 && panel != key,
            "tab keys must be nonzero and distinct"
        );
        Self {
            key,
            panel,
            value,
            label: label.into(),
            content: content.into(),
            icon: None,
            enabled: true,
        }
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn icon(mut self, icon: impl Into<Node>) -> Self {
        self.icon = Some(icon.into());
        self
    }
}

/// A controlled tab strip that emits `ItemPress` with the selected tab's value.
pub struct Tabs {
    key: u64,
    action: u64,
    label: String,
    selected: Option<u64>,
    width: TabsWidth,
    tabs: Vec<Tab>,
}

impl Tabs {
    pub fn new(
        key: u64,
        action: u64,
        label: impl Into<String>,
        tabs: impl IntoIterator<Item = Tab>,
    ) -> Self {
        assert_ne!(key, 0, "Tabs require a stable nonzero key");
        Self {
            key,
            action,
            label: label.into(),
            selected: None,
            width: TabsWidth::Fixed,
            tabs: tabs.into_iter().collect(),
        }
    }

    pub fn selected(mut self, value: u64) -> Self {
        self.selected = Some(value);
        self
    }

    pub fn width(mut self, width: TabsWidth) -> Self {
        self.width = width;
        self
    }
}

impl From<Tabs> for Node {
    fn from(tabs: Tabs) -> Self {
        let selected = tabs
            .tabs
            .iter()
            .find(|tab| tab.enabled && Some(tab.value) == tabs.selected)
            .or_else(|| tabs.tabs.iter().find(|tab| tab.enabled))
            .map(|tab| tab.key);
        let mut buttons = Vec::with_capacity(tabs.tabs.len());
        let mut panels = Vec::with_capacity(tabs.tabs.len());
        for tab in tabs.tabs {
            let active = selected == Some(tab.key);
            let mut button = Button::new(tab.key, tabs.action, tab.label)
                .size(ButtonSize::L)
                .variant(ButtonVariant::Ghost)
                .enabled(tab.enabled);
            if let Some(icon) = tab.icon {
                button = button.leading(icon);
            }
            let mut button = Self::from(button)
                .action_item(tab.value)
                .semantic(Semantic::Tab { panel: tab.panel })
                .classes(classes!("hover:bg-ripple"));
            button.choice = Some(Choice {
                kind: ChoiceKind::Tab,
                state: active.into(),
                group: 0,
                tab_stop: false,
            });
            if tabs.width == TabsWidth::Fixed {
                button = button
                    .flex(1.0)
                    .flex_shrink(1.0)
                    .flex_basis(Basis::Pixels(0.0));
                button.clip_contents = true;
            }
            buttons.push(button);
            let panel = Self::column()
                .key(tab.panel)
                .semantic(Semantic::TabPanel { tab: tab.key })
                .inert(!active)
                .child(tab.content);
            panels.push(if active { panel } else { panel.height(0.0) });
        }
        group_choices(tabs.key, &mut buttons);
        let padding = Edges::axes(4.0, 3.0);
        let strip = match tabs.width {
            TabsWidth::Fixed => Self::row().padding_edges(padding),
            TabsWidth::Scroll => Self::scroll_view()
                .direction(Direction::Row)
                .height(48.0)
                .content_padding(padding)
                .scroll_edge_fade(crate::ScrollEdgeFade::new(14.0).color_role(ColorRole::Field)),
        }
        .key(tabs.key)
        .semantic(Semantic::TabList)
        .accessible_name(tabs.label)
        .gap(4.0)
        .radius(9.0)
        .background_role(ColorRole::Field)
        .children(buttons);
        Self::column()
            .gap(8.0)
            .child(strip)
            .child(Self::column().children(panels))
    }
}
