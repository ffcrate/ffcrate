use super::*;
use crate::Rect;

/// Open or dismiss the in-app developer menu in a debug host.
pub const TOGGLE_DEV_MENU: u64 = TOGGLE + 20;
/// Start picking an element directly on the application surface.
pub const PICK_ELEMENT: u64 = TOGGLE + 21;
pub const CLOSE_DEV_MENU: u64 = TOGGLE + 22;
pub const CLOSE_INSPECTOR: u64 = TOGGLE + 23;
const TOUCH_TARGETS: u64 = TOGGLE + 24;
const MOVE_PICKER: u64 = TOGGLE + 25;
const OPEN_RECORDER: u64 = TOGGLE + 26;
pub const PICK_FROM_INSPECTOR: u64 = TOGGLE + 29;
pub const TOGGLE_INSPECTOR_WINDOW: u64 = TOGGLE + 30;

/// The developer surface visible above an application window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeveloperMode {
    #[default]
    Closed,
    Menu,
    Picker,
    Selecting,
}

impl DeveloperMode {
    pub fn is_picking(self) -> bool {
        matches!(self, Self::Picker | Self::Selecting)
    }
}

#[derive(Default)]
pub(super) struct DeveloperMenu {
    window: Option<u64>,
    mode: DeveloperMode,
    at_top: bool,
    touch_targets: bool,
}

impl Inspector {
    pub fn developer_mode(&self, window: u64) -> DeveloperMode {
        if self.developer.window == Some(window) {
            self.developer.mode
        } else {
            DeveloperMode::Closed
        }
    }

    pub fn developer_at_top(&self) -> bool {
        self.developer.at_top
    }

    pub fn developer_touch_targets(&self) -> bool {
        self.developer.touch_targets
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn picking_element(&self) -> bool {
        self.developer.mode.is_picking()
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn picking_window(&self) -> Option<u64> {
        self.developer.window.filter(|_| self.picking_element())
    }

    pub fn dismiss_dev_menu(&mut self, window: u64) -> bool {
        if self.developer.window != Some(window) {
            return false;
        }
        self.developer.window = None;
        self.developer.mode = DeveloperMode::Closed;
        true
    }

    /// Apply a menu or inline inspector command to its application window.
    pub fn developer_action(&mut self, window: u64, action: u64) -> bool {
        let mode = self.developer_mode(window);
        match action {
            TOGGLE_DEV_MENU if mode == DeveloperMode::Menu => {
                self.dismiss_dev_menu(window);
            }
            TOGGLE_DEV_MENU => {
                self.developer.window = Some(window);
                self.developer.mode = DeveloperMode::Menu;
            }
            PICK_ELEMENT | PICK_FROM_INSPECTOR => {
                self.developer.window = Some(window);
                self.developer.mode = if action == PICK_FROM_INSPECTOR {
                    DeveloperMode::Selecting
                } else {
                    DeveloperMode::Picker
                };
                self.section = 0;
                if self.window() != Some(window) {
                    self.selected = None;
                    self.editor = None;
                }
                self.selected_window = Some(window);
                self.show_model = false;
                #[cfg(feature = "desktop")]
                self.hover(None);
            }
            CLOSE_DEV_MENU => return self.dismiss_dev_menu(window),
            TOUCH_TARGETS if mode == DeveloperMode::Picker => {
                self.developer.touch_targets = !self.developer.touch_targets;
            }
            MOVE_PICKER if mode == DeveloperMode::Picker => {
                self.developer.at_top = !self.developer.at_top;
            }
            TOGGLE_PERFORMANCE if mode == DeveloperMode::Menu => {
                self.dismiss_dev_menu(window);
                self.performance_visible = !self.performance_visible;
            }
            OPEN_RECORDER if mode == DeveloperMode::Menu => {
                self.dismiss_dev_menu(window);
                self.performance_visible = true;
                self.performance_expanded = true;
                self.performance_page = PERFORMANCE_RECORD;
            }
            id if mode == DeveloperMode::Picker
                && (VIEW_ROW..VIEW_ROW + LIMIT as u64).contains(&id) =>
            {
                if let Some(row) = self.row_for_action(id) {
                    self.select_element(row.identity.clone());
                }
            }
            _ => return false,
        }
        true
    }

    fn select_element(&mut self, identity: String) {
        self.selected = Some(identity);
        self.show_views = true;
        self.show_model = false;
        self.editor = None;
    }

    #[cfg(feature = "desktop")]
    fn native_row(&self, window: u64, mut keys: impl Iterator<Item = u64>) -> Option<&Row> {
        let tree = self.trees.get(&window)?;
        let row = keys.find_map(|key| {
            tree.rows
                .iter()
                .find(|row| row.component_depth.is_none() && row.native_key == key)
        })?;
        Some(tree.control_at(row))
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn preview_native(&mut self, window: u64, keys: impl Iterator<Item = u64>) -> bool {
        let identity = self
            .native_row(window, keys)
            .map(|row| row.identity.clone());
        if self.hovered == identity {
            return false;
        }
        self.hovered = identity;
        true
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn pick_native(&mut self, window: u64, keys: impl Iterator<Item = u64>) -> bool {
        let identity = self
            .native_row(window, keys)
            .map(|row| row.identity.clone());
        self.pick_identity(window, identity)
    }

    #[cfg(feature = "web")]
    pub fn pick_dom(&mut self, window: u64, id: &str) -> bool {
        let identity = self.trees.get(&window).and_then(|tree| {
            tree.rows
                .iter()
                .find(|row| row.component_depth.is_none() && row.dom_id == id)
                .map(|row| tree.control_at(row).identity.clone())
        });
        self.pick_identity(window, identity)
    }

    #[cfg(any(feature = "desktop", feature = "web"))]
    fn pick_identity(&mut self, window: u64, identity: Option<String>) -> bool {
        let mode = self.developer_mode(window);
        if !mode.is_picking() {
            return false;
        }
        let Some(identity) = identity else {
            return false;
        };
        self.select_element(identity);
        #[cfg(feature = "desktop")]
        self.hover(None);
        if mode == DeveloperMode::Selecting {
            self.dismiss_dev_menu(window);
        }
        true
    }

    pub fn picked_element(&self, window: u64) -> Option<Highlight<'_>> {
        if !self.developer_mode(window).is_picking() {
            return None;
        }
        self.target(self.picked(self.trees.get(&window)?)?)
    }

    /// Build the compact debug UI. Hosts supply the selected node's last measured frame.
    pub fn developer_panel(&self, window: u64, frame: Option<Rect>) -> Option<Node> {
        self.developer_panel_with_refresh(window, frame, None)
    }

    pub(crate) fn developer_panel_with_refresh(
        &self,
        window: u64,
        frame: Option<Rect>,
        refresh: Option<diagnostics::RefreshInfo<'_>>,
    ) -> Option<Node> {
        let mode = self.developer_mode(window);
        if mode == DeveloperMode::Closed {
            return None;
        }
        let tree = self.trees.get(&window);
        let theme = tree.map_or_else(Theme::default, |tree| tree.theme);
        if mode == DeveloperMode::Selecting {
            return Some(crate::view! {
                <Row theme={theme} class="items-center gap-2 rounded-lg border-border bg-background px-3">
                    <Text class="flex-1 text-primary text-sm" text="Select a control in the app" wrap={true}/>
                    {control(CLOSE_DEV_MENU, "Cancel")}
                </Row>
            });
        }
        let picker = mode == DeveloperMode::Picker;
        let title = if picker {
            "Element inspector"
        } else {
            "Developer menu"
        };
        let panel = Node::column()
            .theme(theme)
            .accessible_name(title)
            .padding(12.0)
            .gap(8.0)
            .radius(12.0)
            .border_role(ColorRole::Border)
            .background_role(Background)
            .child(
                Node::row().align(Align::Center).gap(7.0).children([
                    Node::heading(2)
                        .text(title)
                        .font_size(19.0)
                        .bold(true)
                        .color_role(Text)
                        .flex(1.0),
                    control(CLOSE_DEV_MENU, "Done"),
                ]),
            );
        match mode {
            DeveloperMode::Closed => None,
            DeveloperMode::Menu => Some(
                panel.child(
                    Node::scroll_view()
                        .key(TOGGLE + 37)
                        .flex(1.0)
                        .gap(6.0)
                        .children(refresh.map(refresh_summary))
                        .children([
                            menu_row(
                                PICK_ELEMENT,
                                "Inspect element",
                                "Pick a view directly on the screen",
                            ),
                            menu_row(
                                TOGGLE,
                                "Open DevTools",
                                "Component tree, state, and profiler",
                            ),
                            menu_row(
                                diagnostics::OPEN,
                                "Diagnostics",
                                "Review warnings, errors and slow callbacks",
                            )
                            .enabled(!self.diagnostics().is_empty()),
                            menu_row(
                                TOGGLE_PERFORMANCE,
                                if self.performance_visible {
                                    "Hide performance monitor"
                                } else {
                                    "Show performance monitor"
                                },
                                "Live UI and worker graphs",
                            ),
                            menu_row(
                                OPEN_RECORDER,
                                "Record a performance trace",
                                "Capture and export UI timings",
                            ),
                        ]),
                ),
            ),
            DeveloperMode::Picker => Some(
                panel
                    .child(
                        Node::row()
                            .gap(6.0)
                            .flex_wrap(crate::FlexWrap::Wrap)
                            .children([
                                control(TOGGLE_DEV_MENU, "Menu"),
                                control(TOUCH_TARGETS, "Touch targets")
                                    .selected(self.developer.touch_targets)
                                    .background_role(if self.developer.touch_targets {
                                        Selection
                                    } else {
                                        Surface
                                    }),
                                control(
                                    MOVE_PICKER,
                                    if self.developer.at_top {
                                        "Move down"
                                    } else {
                                        "Move up"
                                    },
                                ),
                            ]),
                    )
                    .child(self.element_summary(tree, frame)),
            ),
            DeveloperMode::Selecting => unreachable!(),
        }
    }

    fn element_summary(&self, tree: Option<&Tree>, frame: Option<Rect>) -> Node {
        let mut details = Node::scroll_view()
            .key(TOGGLE + 38)
            .accessible_name("Inspected element properties")
            .flex(1.0)
            .content_padding(Edges::all(8.0))
            .gap(5.0)
            .radius(6.0)
            .background_role(Surface);
        let Some((tree, row)) = tree.and_then(|tree| self.picked(tree).map(|row| (tree, row)))
        else {
            return details
                .child(label("Tap an element in the app to inspect it.", Secondary).wrap(true));
        };

        let mut path = row.position.as_str();
        let mut parents = Vec::new();
        if row.component_depth.is_none()
            && let Some(item) = tree.rows.iter().enumerate().rev().find(|(_, candidate)| {
                candidate.position == path && candidate.component_depth.is_some()
            })
        {
            parents.push(item);
        }
        while parents.len() < 3 {
            let Some((parent, _)) = path.rsplit_once('.') else {
                break;
            };
            path = parent;
            if let Some(item) = tree.rows.iter().enumerate().find(|(_, candidate)| {
                candidate.position == parent && candidate.component_depth.is_none()
            }) {
                parents.push(item);
            }
        }

        details = details.child(Node::row().align(Align::Center).gap(6.0).children([
            label(&row.name, Focus).bold(true).font_size(15.0).flex(1.0),
            control(TOGGLE, "Open in DevTools"),
        ]));
        if let Some(frame) = frame {
            details = details.child(label(
                format!(
                    "{:.1} × {:.1}   ·   x {:.1}  y {:.1}",
                    frame.width, frame.height, frame.x, frame.y
                ),
                Secondary,
            ));
        }
        if !parents.is_empty() {
            details = details.child(
                Node::row()
                    .gap(5.0)
                    .flex_wrap(crate::FlexWrap::Wrap)
                    .children(
                        parents
                            .into_iter()
                            .rev()
                            .map(|(index, parent)| control(VIEW_ROW + index as u64, &parent.name)),
                    ),
            );
        }
        details.children(row.values.iter().map(|value| {
            let name = if value.name.is_empty() {
                &value.kind
            } else {
                &value.name
            };
            label(format!("{name} · {}", value.value), Text).wrap(true)
        }))
    }
}

fn refresh_summary(info: diagnostics::RefreshInfo<'_>) -> Node {
    let active = info.active_module.map_or_else(
        || String::from("Bundled scene"),
        |name| format!("Loaded {name}"),
    );
    crate::view! {
        <View class="gap-1 p-3 rounded-lg bg-surface">
            <Text class="text-primary font-semibold" text="Fast Refresh"/>
            <Text class="text-primary text-sm" text={active} wrap={true}/>
            <Text class="text-secondary text-sm" text={info.transport} wrap={true}/>
            <Text class="text-secondary text-sm" text={info.source} wrap={true}/>
        </View>
    }
}

pub(super) fn control(action: u64, title: &str) -> Node {
    Node::pressable()
        .key(action)
        .action(action)
        .height(36.0)
        .padding_xy(9.0, 4.0)
        .radius(6.0)
        .background_role(Surface)
        .classes(crate::classes!("hover:bg-control-hover"))
        .child(label(title, Text))
}

fn menu_row(action: u64, title: &str, description: &str) -> Node {
    Node::pressable()
        .key(action)
        .action(action)
        .accessible_name(title)
        .axis(Axis::Horizontal)
        .align(Align::Center)
        .height(52.0)
        .padding_xy(11.0, 4.0)
        .gap(7.0)
        .radius(7.0)
        .background_role(Surface)
        .classes(crate::classes!("hover:bg-control-hover"))
        .child(Node::column().flex(1.0).gap(3.0).children([
            label(title, Text).font_size(14.0).bold(true),
            label(description, Secondary).font_size(11.0),
        ]))
        .child(label("›", Secondary).font_size(17.0))
}
