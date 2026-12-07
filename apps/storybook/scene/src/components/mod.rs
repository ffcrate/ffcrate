//! Shared, editable component stories and their fixtures.
use ffcrate::{
    Action, ActionKind, Align, Button, ButtonSize, ColorRole, Edges, FlexWrap, Model, Node,
    Semantic, Switch, View, WindowCommand, routing::Route,
};

use crate::catalog::{Availability, Story, StoryView};

pub mod examples;
pub mod parameters;
mod sample;
mod sheet;

use parameters::{Kind, fields, parse_color, presets};

pub const SET_ARG: u64 = 211_010;
pub const RESET_ARGS: u64 = 211_011;
const PRESET: u64 = 211_020;
const EDIT: u64 = 211_100;
const CHOICE: u64 = 213_000;
const CHOICES_PER_FIELD: u64 = 16;
const LIMIT_FIELDS: u64 = 32;

pub struct Component {
    pub slug: &'static str,
    pub group: &'static str,
    pub doc: &'static str,
}

macro_rules! components {
    ($($slug:literal => $name:literal, $group:literal, $summary:literal;)*) => {
        pub const COMPONENTS: &[Component] = &[$(
            Component { slug: $slug, group: $group, doc: concat!("/components/", $slug, "/") },
        )*];
        pub const ROUTES: &[Route<Story>] = &[$(
            Route::new(concat!("/components/", $slug, "/"), "",
                Story::new(240, $name, $name, $summary, Availability::Shared, render_story)),
        )*];
    };
}

components! {
    "button" => "Button", "Inputs & actions", "Change a button’s label, variants, states and appearance.";
    "button-group" => "ButtonGroup", "Inputs & actions", "Compare adjacent buttons with a shared size, variant and state.";
    "pressable" => "Pressable", "Inputs & actions", "Try a custom press target and ripple.";
    "progress" => "Progress", "Inputs & actions", "Adjust progress, loading and indeterminate animation.";
    "skeleton" => "Skeleton", "Inputs & actions", "Compare placeholders with a loaded report.";
    "disclosure" => "Disclosure", "Inputs & actions", "Expand or collapse an inline region.";
    "form" => "Form", "Inputs & actions", "Try submissions with a configurable input.";
    "field" => "Field", "Inputs & actions", "Edit the caption, value, validation and help text.";
    "input" => "Input", "Inputs & actions", "Try a single-line input in editable, invalid and read-only states.";
    "text-area" => "TextArea", "Inputs & actions", "Try multiline input and validation.";
    "checkbox" => "Checkbox", "Inputs & actions", "Preview checked, unchecked and mixed selection.";
    "radio" => "Radio", "Inputs & actions", "Compare selected and disabled states.";
    "radio-group" => "RadioGroup", "Inputs & actions", "Change the selected item or disable the group.";
    "switch" => "Switch", "Inputs & actions", "Compare on, off and disabled switches.";
    "select" => "Select", "Inputs & actions", "Try search, clearing and multiple selection.";
    "column" => "Column", "Layout & data", "Explore vertical flow, gaps and alignment.";
    "row" => "Row", "Layout & data", "Explore horizontal flow, gaps and alignment.";
    "grid" => "Grid", "Layout & data", "Adjust the number of grid tracks and the gap.";
    "stack" => "Stack", "Layout & data", "Change the offset between overlapping children.";
    "spacer" => "Spacer", "Layout & data", "Adjust the space between neighbouring views.";
    "scroll-view" => "ScrollView", "Layout & data", "Change the viewport and scroll through rows.";
    "sticky-sidebar" => "StickySidebar", "Layout & data", "Keep filters visible beside a long list.";
    "flash-list" => "FlashList", "Layout & data", "Change the size of a virtualized list.";
    "virtual-rows" => "VirtualRows", "Layout & data", "Change the number of virtualized custom rows.";
    "table" => "Table", "Layout & data", "Change the data size and use a sortable column.";
    "text" => "Text", "Text & media", "Edit text, weight and size.";
    "image" => "Image", "Text & media", "Compare image fitting and viewport height.";
    "icon" => "Icon", "Text & media", "Choose a typed glyph, size and color role.";
    "rich-editor" => "Rich document editor", "Text & media", "Edit an inline rich document and its field states.";
    "markdown" => "Markdown", "Text & media", "Change Markdown and inspect the rich document.";
    "popup" => "Popup", "Layers", "Change placement and outside press delivery.";
    "popover" => "Popover", "Layers", "Change placement or open the surface.";
    "dialog" => "Dialog", "Layers", "Open a modal surface and change dismissal.";
    "tooltip" => "Tooltip", "Layers", "Edit text, delay and anchor placement.";
    "portal" => "Portal", "Layers", "Move an editor into a layer and back while editing.";
    "bottom-sheet" => "Bottom Sheet", "Layers", "Try detents, dragging, keyboard-safe input and dismissal.";
    "backdrop-blur" => "Backdrop blur", "Layers", "Change blur strength over an image.";
    "gesture-detector" => "GestureDetector", "Interaction & system", "Try recognizers and inspect the last gesture.";
    "navigation-stack" => "NavigationStack", "Interaction & system", "Open independent screens and restore their drafts.";
    "slot" => "Slot", "Interaction & system", "Keep a layout mounted while replacing its child route.";
    "link" => "Link", "Interaction & system", "Edit the label of a semantic navigation link.";
    "app-link" => "AppLink", "Interaction & system", "Edit a link that activates an application route.";
    "context-menu" => "ContextMenu", "Interaction & system", "Edit a menu item and open the menu from its target.";
    "title-bar" => "TitleBar", "Interaction & system", "Try a custom window header in a simulated window.";
    "window-button" => "WindowButton", "Interaction & system", "Preview window controls and window states.";
    "menu-bar-extra" => "MenuBarExtra", "Interaction & system", "Show the contents of a status bar panel.";
    "palette" => "Palette", "Interaction & system", "Choose a color role and compare it with adjacent tones.";
}

pub fn from_path(path: &str) -> Option<&'static Component> {
    let slug = path.strip_prefix("/components/")?.strip_suffix('/')?;
    COMPONENTS.iter().find(|component| component.slug == slug)
}

pub fn control_slug(path: &str) -> Option<&'static str> {
    from_path(path)
        .map(|component| component.slug)
        .or(match path {
            "/chat-composer/" => Some("chat-composer"),
            "/counter/" => Some("counter"),
            "/form/" => Some("handoff-form"),
            "/table/" => Some("activity-table"),
            _ => None,
        })
}

fn render_story(cx: &StoryView<'_>) -> Vec<Node> {
    let Some(component) = from_path(cx.path) else {
        return Vec::new();
    };
    let width = cx
        .model
        .dimensions(cx.view.window)
        .map_or(520.0, |dimensions| {
            (dimensions.content().width() - 48.0).clamp(150.0, 620.0)
        });
    vec![sample(cx.model, cx.view, component.slug, width)]
}

fn identity(slug: &str) -> u64 {
    slug.bytes().fold(0x636f_6d70_u64, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(byte.into())
    })
}

fn store_key(window: u64, slug: &str, name: &str) -> String {
    format!("storybook:{window}:{slug}:{name}")
}

struct Args<'a> {
    model: &'a Model,
    slug: &'a str,
    window: u64,
    scoped: bool,
}

impl<'a> Args<'a> {
    fn new(model: &'a Model, view: &View, slug: &'a str) -> Self {
        Self {
            model,
            slug,
            window: view.window,
            scoped: !view.route.starts_with("component:"),
        }
    }

    fn for_action(model: &'a Model, action: &Action, slug: &'a str) -> Self {
        Self {
            model,
            slug,
            window: action.window,
            scoped: !action.route.starts_with("component:"),
        }
    }

    fn parameter(&self, name: &str) -> &'a str {
        if !self.scoped {
            return self.model.get(&format!("knob:{name}"));
        }
        let value = self.model.get(&store_key(self.window, self.slug, name));
        value.strip_prefix(':').unwrap_or_else(|| {
            fields(self.slug)
                .find(|parameter| parameter.id == name)
                .map_or("", |param| param.default)
        })
    }

    fn runtime(&self, name: &str) -> &'a str {
        let key = self.runtime_key(name);
        self.model.get(&key)
    }

    fn runtime_key(&self, name: &str) -> String {
        if self.scoped {
            store_key(self.window, self.slug, &format!("runtime:{name}"))
        } else {
            name.to_owned()
        }
    }

    fn node_key(&self, key: u64) -> u64 {
        if self.scoped {
            identity(self.slug).rotate_left(11) ^ key
        } else {
            key
        }
    }

    fn current(&self, state: &str, parameter: &str) -> &'a str {
        let value = self.runtime(state);
        if self.scoped {
            value
                .strip_prefix(':')
                .unwrap_or_else(|| self.parameter(parameter))
        } else if value.is_empty() {
            self.parameter(parameter)
        } else {
            value
        }
    }

    fn live_value(&self, name: &str) -> Option<&'a str> {
        Some(match (self.slug, name) {
            ("select", "open") => sample::select_open(self),
            ("popup" | "popover" | "dialog" | "portal" | "disclosure", "open") => {
                self.current("open", name)
            }
            ("checkbox", "state") | ("radio" | "switch", "checked") => self.current("choice", name),
            ("radio-group", "selected-option") => self.current("last-radio", name),
            ("field" | "input" | "form" | "text-area" | "rich-editor" | "markdown", "draft") => {
                self.current("text", name)
            }
            ("title-bar" | "window-button", "window-mode") | ("menu-bar-extra", "status-open") => {
                self.parameter(name)
            }
            _ => return None,
        })
    }

    fn control_value(&self, name: &str) -> &'a str {
        self.live_value(name)
            .unwrap_or_else(|| self.parameter(name))
    }
}

/// Values maintained by the interactive example as well as by its controls.
pub fn live_controls<'a>(
    model: &'a Model,
    view: &View,
    slug: &'a str,
) -> impl Iterator<Item = (&'static str, &'a str)> {
    let args = Args::new(model, view, slug);
    fields(slug).filter_map(move |parameter| {
        let value = args.live_value(parameter.id)?;
        parameter.validates(value).then_some((parameter.id, value))
    })
}

pub(crate) fn example_parameter<'a>(
    model: &'a Model,
    window: u64,
    slug: &str,
    name: &str,
) -> &'a str {
    let value = model.get(&store_key(window, slug, name));
    if let Some(value) = value.strip_prefix(':') {
        return value;
    }
    let legacy = model.get(&format!("knob:{name}"));
    if legacy.is_empty() {
        fields(slug)
            .find(|parameter| parameter.id == name)
            .map_or("", |param| param.default)
    } else {
        legacy
    }
}

pub(crate) fn revision(model: &Model, window: u64, slug: &str) -> i64 {
    model.number(&store_key(window, slug, "revision"))
}

/// Render the same configurable view in the catalogue, browser profile and documentation.
pub fn sample(model: &Model, view: &View, slug: &str, width: f32) -> Node {
    let args = Args::new(model, view, slug);
    let node = sample::view(&args, view, width);
    if !args.scoped {
        return node;
    }
    let mut surface = Node::column()
        .key(args.node_key(19))
        .padding(args.parameter("stage-padding").parse().unwrap_or(16.0))
        .gap(10.0)
        .radius(11.0)
        .border_role(ColorRole::Border)
        .background_role(ColorRole::Surface)
        .child(node);
    if let Some(color) = parse_color(args.parameter("stage-background")) {
        surface = surface.background(color);
    }
    surface
}

fn set(model: &mut Model, window: u64, slug: &str, name: &str, value: &str) {
    let Some(parameter) = fields(slug).find(|parameter| parameter.id == name) else {
        return;
    };
    if !parameter.validates(value) {
        return;
    }
    model.set(store_key(window, slug, name), format!(":{value}"));
    if slug == "select" && name == "open" {
        let mut action = Action::new(0, SET_ARG, ActionKind::Change);
        action.window = window;
        sample::sync_select_open(model, &action, value);
    }
    if slug == "handoff-form" && name == "scenario" {
        crate::portable::form_scenario(model, value);
    }
    let runtime = match name {
        "draft" => "text",
        "open" => "open",
        "state" | "checked" => "choice",
        "selected-option" => "last-radio",
        _ => return,
    };
    model.set(store_key(window, slug, &format!("runtime:{runtime}")), "");
}

fn reset(model: &mut Model, window: u64, slug: &str) {
    for parameter in fields(slug) {
        model.set(store_key(window, slug, parameter.id), "");
        if matches!(parameter.kind, Kind::Color | Kind::Number { .. }) {
            model.set(
                store_key(window, slug, &format!("draft:{}", parameter.id)),
                "",
            );
        }
    }
    for runtime in [
        "text",
        "open",
        "choice",
        "choice-revision",
        "last-radio",
        "count",
        "events",
    ] {
        model.set(store_key(window, slug, &format!("runtime:{runtime}")), "");
    }
    let revision = store_key(window, slug, "revision");
    model.set(
        &revision,
        model.number(&revision).saturating_add(1).to_string(),
    );
    if slug == "select" {
        sample::reset_select(model, window);
    }
    if slug == "bottom-sheet" {
        sheet::reset(model, window);
    }
    if slug == "handoff-form" {
        crate::portable::form_scenario(model, "blank");
    }
}

fn note_event(model: &mut Model, action: &Action, slug: &str) {
    if !matches!(
        action.kind,
        ActionKind::Press
            | ActionKind::Change
            | ActionKind::ItemPress
            | ActionKind::Submit
            | ActionKind::PanEnd
            | ActionKind::Selection
            | ActionKind::Key
    ) {
        return;
    }
    let key = store_key(action.window, slug, "runtime:events");
    let event = format!("{:?}", action.kind);
    let recent = model.get(&key);
    if recent.lines().next() != Some(&event) {
        let items: Vec<_> = std::iter::once(event.as_str())
            .chain(recent.lines().take(5))
            .collect();
        model.set(key, items.join("\n"));
    }
}

/// Dispatch a component story or its controls. Handles sample actions before the gallery.
pub fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
    slug: &str,
) -> bool {
    if action.id == SET_ARG && action.kind == ActionKind::Change {
        if let Some((name, value)) = action.value.split_once('\n') {
            set(model, action.window, slug, name, value);
        }
        return true;
    }
    if action.id == RESET_ARGS && action.kind == ActionKind::Press {
        reset(model, action.window, slug);
        return true;
    }
    if action.kind == ActionKind::Press
        && let Some(preset) = action
            .id
            .checked_sub(PRESET)
            .and_then(|index| presets(slug).get(index as usize))
    {
        reset(model, action.window, slug);
        for &(name, value) in preset.args {
            set(model, action.window, slug, name, value);
        }
        return true;
    }
    if let Some(index) = action
        .id
        .checked_sub(EDIT)
        .filter(|index| *index < LIMIT_FIELDS)
        && let Some(parameter) = fields(slug).nth(index as usize)
    {
        match (parameter.kind, action.kind) {
            (Kind::Toggle, ActionKind::Press) => {
                let old = Args::for_action(model, action, slug).control_value(parameter.id);
                set(
                    model,
                    action.window,
                    slug,
                    parameter.id,
                    if old == "on" { "off" } else { "on" },
                );
            }
            (Kind::Text | Kind::Number { .. } | Kind::Color, ActionKind::Change) => {
                if matches!(parameter.kind, Kind::Color | Kind::Number { .. })
                    && action.value.len() <= 16
                {
                    model.set(
                        store_key(action.window, slug, &format!("draft:{}", parameter.id)),
                        format!(":{}", action.value),
                    );
                }
                set(model, action.window, slug, parameter.id, &action.value);
            }
            _ => {}
        }
        return true;
    }
    if action.kind == ActionKind::Press
        && let Some(index) = action
            .id
            .checked_sub(CHOICE)
            .filter(|index| *index < LIMIT_FIELDS * CHOICES_PER_FIELD)
        && let Some(parameter) = fields(slug).nth((index / CHOICES_PER_FIELD) as usize)
        && let Kind::Choice(options) = parameter.kind
        && let Some(&(value, _)) = options.get((index % CHOICES_PER_FIELD) as usize)
    {
        set(model, action.window, slug, parameter.id, value);
        return true;
    }
    if sample::update(model, action, commands, slug) {
        if !action.route.starts_with("component:") {
            note_event(model, action, slug);
        }
        return true;
    }
    false
}

pub fn controls(model: &Model, view: &View, slug: &str) -> Node {
    let args = Args::new(model, view, slug);
    let header = Node::row()
        .gap(8.0)
        .align(Align::Center)
        .child(Node::heading(2).text("Controls").font_size(18.0).flex(1.0))
        .child(Button::new(args.node_key(RESET_ARGS), RESET_ARGS, "Reset").size(ButtonSize::S));
    let mut panel = Node::column()
        .gap(12.0)
        .accessible_name("Story controls")
        .child(header);
    if !presets(slug).is_empty() {
        panel = panel.child(Node::row().flex_wrap(FlexWrap::Wrap).gap(5.0).children(
            presets(slug).iter().enumerate().map(|(index, preset)| {
                let id = PRESET + index as u64;
                let selected = fields(slug).all(|parameter| {
                    let value = preset
                        .args
                        .iter()
                        .find(|(name, _)| *name == parameter.id)
                        .map_or(parameter.default, |(_, value)| *value);
                    args.control_value(parameter.id) == value
                });
                Node::from(
                    Button::new(args.node_key(id), id, preset.name)
                        .size(ButtonSize::S)
                        .selected(selected),
                )
            }),
        ));
    }
    panel = panel.children(fields(slug).enumerate().map(|(index, parameter)| {
        let id = EDIT + index as u64;
        let key = args.node_key(id);
        let value = args.control_value(parameter.id);
        match parameter.kind {
            Kind::Toggle => Switch::new(key, id, parameter.label, value == "on").into(),
            Kind::Choice(options) => Node::column()
                .gap(5.0)
                .child(
                    Node::label()
                        .text(parameter.label)
                        .font_size(12.0)
                        .color_role(ColorRole::Secondary),
                )
                .child(
                    Node::row().gap(5.0).flex_wrap(FlexWrap::Wrap).children(
                        options
                            .iter()
                            .enumerate()
                            .map(|(option, &(target, label))| {
                                let id = CHOICE + index as u64 * CHOICES_PER_FIELD + option as u64;
                                Node::from(
                                    Button::new(args.node_key(id), id, label)
                                        .size(ButtonSize::S)
                                        .selected(target == value),
                                )
                            }),
                    ),
                ),
            Kind::Text | Kind::Number { .. } | Kind::Color => {
                let draft = model.get(&store_key(
                    view.window,
                    slug,
                    &format!("draft:{}", parameter.id),
                ));
                let value = draft.strip_prefix(':').unwrap_or(value);
                let mut field = ffcrate::Field::new(key, id, parameter.label).value(value);
                if matches!(parameter.kind, Kind::Color) {
                    field = field.placeholder("#RRGGBB");
                }
                if let Kind::Number { min, max } = parameter.kind {
                    field = field.help(format!("{min}–{max}"));
                }
                if !parameter.validates(value) {
                    field = field.error("Enter a valid value");
                }
                field.into()
            }
        }
    }));
    let events = args.runtime("events");
    if !events.is_empty() {
        panel = panel.child(
            Node::label()
                .text(format!("Preview actions\n{events}"))
                .font_size(12.0)
                .wrap(true)
                .color_role(ColorRole::Secondary)
                .semantic(Semantic::Status),
        );
    }
    panel
}

fn applied_color(node: Node, input: &str, text: bool) -> Node {
    match parse_color(input) {
        Some(color) if text => node.color(color),
        Some(color) => node.background(color),
        None => node,
    }
}

fn geometry(model: &Model, window: u64) -> (ffcrate::Size, Edges) {
    model.viewport(window).map_or(
        (ffcrate::Size::new(640.0, 600.0), Edges::default()),
        |viewport| {
            (
                viewport.dimensions.root().into(),
                viewport.safe_area().insets().into(),
            )
        },
    )
}
