use super::{Args, applied_color, examples};
use crate::{
    ControlIcon, Gallery, NavIcon,
    catalog::{self, Platform, StoryView},
};
use ffcrate::ColorRole::{
    Accent, AccentSoft, Border, Control, Field as FieldColor, Muted, Positive, Secondary, Surface,
    Text,
};
use ffcrate::{
    Action, ActionKind, Align, Button, ButtonGroup, ButtonShape, ButtonSize, ButtonVariant,
    CheckState, Checkbox, Dialog, Direction, Field, FlashItem, Gesture, GlobalId, IconSize,
    ImageFit, Layer, Model, Node, Placement, Popover, Popup, Progress, ProgressSize, Radio,
    RadioGroup, RichDocument, Scene, Select, SelectOption, SelectState, Switch, Tooltip, Track,
    View, WindowCommand,
};

const PRESS: u64 = 212_100;
const CHANGE: u64 = 212_101;
const CLOSE: u64 = 212_102;
const OPTION: u64 = 212_103;
const SAMPLE: u64 = 212_104;
const PRESS_KEY: u64 = 212_105;
const GUIDE: &str = "/guides/start/";

fn text(value: impl Into<String>, size: f32, role: ffcrate::ColorRole) -> Node {
    Node::label()
        .text(value)
        .font_size(size)
        .color_role(role)
        .wrap(true)
}
fn title(value: impl Into<String>, size: f32) -> Node {
    text(value, size, Text).bold(true)
}
fn surface() -> Node {
    Node::column()
        .padding(16.0)
        .gap(8.0)
        .radius(12.0)
        .background_role(Surface)
        .border_role(Border)
}

fn knob<'a>(model: &Args<'a>, key: &str) -> &'a str {
    model.parameter(key)
}
fn on(model: &Args<'_>, key: &str) -> bool {
    knob(model, key) == "on"
}
fn label_of<'a>(model: &Args<'a>, fallback: &'a str) -> &'a str {
    match knob(model, "label") {
        "" => fallback,
        label => label,
    }
}
fn choice(model: &Args<'_>, key: &str) -> CheckState {
    let value = if model.scoped {
        model.current("choice", key)
    } else if !model.runtime("choice").is_empty()
        && model.runtime("choice-revision") == model.model.get(&format!("knob-revision:{key}"))
    {
        model.runtime("choice")
    } else {
        knob(model, key)
    };
    match value {
        "on" => CheckState::Checked,
        "mixed" => CheckState::Mixed,
        _ => CheckState::Unchecked,
    }
}
fn variant(model: &Args<'_>) -> ButtonVariant {
    match knob(model, "variant") {
        "secondary" => ButtonVariant::Secondary,
        "outline" => ButtonVariant::Outline,
        "ghost" => ButtonVariant::Ghost,
        "danger" => ButtonVariant::Danger,
        _ => ButtonVariant::Primary,
    }
}
fn config_button(model: &Args<'_>, control: Button) -> Button {
    let size = match knob(model, "size") {
        "xs" => ButtonSize::Xs,
        "s" => ButtonSize::S,
        "l" => ButtonSize::L,
        "xl" => ButtonSize::Xl,
        _ => ButtonSize::M,
    };
    let shape = match knob(model, "shape") {
        "pill" => ButtonShape::Pill,
        "square" => ButtonShape::Square,
        _ => ButtonShape::Rounded,
    };
    control
        .size(size)
        .variant(variant(model))
        .shape(shape)
        .touch_target(on(model, "touch"))
        .enabled(!on(model, "disabled"))
        .selected(on(model, "selected"))
        .loading(on(model, "loading"))
}

fn group_button(model: &Args<'_>, key: u64, label: &str, icon: ffcrate::BuiltinIcon) -> Button {
    config_button(model, Button::icon(key, PRESS, label, icon))
}

fn button(model: &Args<'_>, key: u64, label: &str) -> Button {
    let icon = knob(model, "icon");
    let control = if icon == "only" {
        Button::icon(key, PRESS, label, Node::icon(ControlIcon::Checkmark))
    } else {
        Button::new(key, PRESS, label)
    };
    let mut button = config_button(model, control);
    match icon {
        "leading" => button = button.leading(Node::icon(ControlIcon::Checkmark)),
        "trailing" => button = button.trailing(Node::icon(NavIcon::ArrowRight)),
        _ => {}
    }
    button
}

fn styled_button(model: &Args<'_>) -> Node {
    let mut node = Node::from(button(
        model,
        model.node_key(PRESS_KEY),
        label_of(model, if model.scoped { "Save" } else { "Save" }),
    ));
    if knob(model, "interaction") == "pressed" {
        node = node.classes(ffcrate::classes!("pressed:opacity-80"));
    }
    let node = applied_color(node, knob(model, "background"), false);
    let node = applied_color(node, knob(model, "foreground"), true);
    node.preview_style_state(match knob(model, "interaction") {
        "focus" => ffcrate::When::FOCUS,
        "hover" => ffcrate::When::HOVER,
        "pressed" => ffcrate::When::PRESSED.and(ffcrate::When::HOVER),
        _ => ffcrate::When::ALWAYS,
    })
}

fn press_sample(control: impl Into<Node>, count: i64, wide: bool) -> Node {
    Node::column()
        .gap(10.)
        .align(if wide { Align::Stretch } else { Align::Center })
        .child(Node::spacer().height(18.))
        .child(control)
        .child(Node::column().align(Align::Center).child(text(
            format!("Presses: {count}"),
            13.,
            Muted,
        )))
}

fn progress(model: &Args<'_>) -> Node {
    let fraction = knob(model, "value")
        .parse::<f32>()
        .unwrap_or(60.)
        .clamp(0., 100.);
    let size = match knob(model, "size") {
        "s" => ProgressSize::Small,
        "l" => ProgressSize::Large,
        _ => ProgressSize::Medium,
    };
    let bar = Progress::new(model.node_key(SAMPLE))
        .size(size)
        .label("Loading project activity")
        .loading(on(model, "loading"))
        .color(if on(model, "positive") {
            Positive
        } else {
            Accent
        });
    if on(model, "indeterminate") {
        bar.into()
    } else {
        bar.value(fraction / 100.)
            .text(format!("{fraction:.0}%"))
            .into()
    }
}

fn projects() -> [SelectOption; 4] {
    [
        SelectOption::new(1, "Project Atlas · Research")
            .keywords("Research")
            .group("Planning"),
        SelectOption::new(2, "Project Nova · Review")
            .keywords("Final review")
            .group("Planning"),
        SelectOption::new(3, "Project Cove · Design")
            .keywords("Design")
            .group("Delivery")
            .content(
                Node::column()
                    .gap(2.)
                    .child(title("Project Cove · Design", 13.))
                    .child(text("Design workspace", 11., Muted)),
            ),
        SelectOption::new(4, "Project Lake · Delivery")
            .keywords("Review")
            .enabled(false)
            .group("Delivery"),
    ]
}
fn make_select<'a>(model: &Args<'_>, options: &'a [SelectOption]) -> Select<'a> {
    Select::new(model.node_key(SAMPLE), OPTION, "Projects", options)
        .placeholder("Choose a project")
        .multiple(on(model, "multiple"))
        .searchable(on(model, "search"))
        .search_field(
            Node::input()
                .height(36.)
                .padding_xy(10., 5.)
                .radius(6.)
                .font_size(13.)
                .placeholder("Find projects")
                .background_role(FieldColor)
                .border_role(Border),
        )
        .clearable(on(model, "clear"))
        .counter(true)
        .enabled(!on(model, "disabled"))
        .max_list_height(136.)
}

fn field(model: &Args<'_>, component: &str) -> Node {
    let mut field = Field::new(model.node_key(SAMPLE), CHANGE, label_of(model, "Comment"))
        .value(model.current("text", "draft"))
        .placeholder(if model.scoped {
            knob(model, "placeholder")
        } else {
            "Enter a note"
        })
        .required(on(model, "required"))
        .read_only(on(model, "readonly"))
        .enabled(!on(model, "disabled"));
    if matches!(component, "text-area" | "rich-editor") {
        field = field.multiline();
    }
    if component == "rich-editor" && model.current("text", "draft").is_empty() {
        field = field.document(RichDocument::from_markdown(
            "**Project Atlas** · editable draft",
        ));
    }
    if on(model, "error") {
        field = field.error("Check the value of the field.");
    }
    if on(model, "help") {
        field = field.help("The note will remain in the report.");
    }
    field.into()
}

fn layer(model: &Args<'_>, component: &str) -> Node {
    let open = is_open(model);
    let id = GlobalId::new(model.node_key(320));
    let placement = match knob(model, "placement") {
        "above" => Placement::Above,
        "right" => Placement::Right,
        "left" => Placement::Left,
        _ => Placement::Below,
    };
    let anchor = Button::new(
        model.node_key(PRESS_KEY),
        PRESS,
        if component == "tooltip" {
            "Show the indicator"
        } else {
            "Open the layer"
        },
    )
    .variant(ButtonVariant::Outline);
    let content = surface()
        .width(216.)
        .child(text("Project Atlas", 14., Secondary))
        .child(Button::new(model.node_key(120), CLOSE, "Close").variant(ButtonVariant::Secondary));
    let editor = Node::column().gap(5.).child(
        Field::new(model.node_key(SAMPLE), CHANGE, "Project note")
            .value(model.current("text", "draft")),
    );
    let overlay: Option<Node> = match component {
        "tooltip" => Some(
            Tooltip::new(
                id,
                model.node_key(PRESS_KEY),
                label_of(model, "Items completed"),
            )
            .placement(placement)
            .delay_ms(knob(model, "delay").parse().unwrap_or(350))
            .into(),
        ),
        "portal" => Some(if open {
            ffcrate::Portal::new(id, editor)
                .layer(Layer::anchored(model.node_key(PRESS_KEY), placement))
                .into()
        } else {
            ffcrate::Portal::new(id, editor).into()
        }),
        "popup" if open => Some(
            Popup::new(id, model.node_key(PRESS_KEY), content)
                .placement(placement)
                .on_dismiss(CLOSE)
                .pass_through_on_outside(on(model, "passthrough"))
                .into(),
        ),
        "popover" if open => Some(
            Popover::new(id, model.node_key(PRESS_KEY), "Report", content)
                .placement(placement)
                .on_dismiss(CLOSE)
                .into(),
        ),
        "dialog" if open => Some(
            Dialog::new(id, "Check the report", content)
                .on_dismiss(CLOSE)
                .dismiss_on_outside(on(model, "dismiss"))
                .into(),
        ),
        _ => None,
    };
    Node::column()
        .align(Align::Center)
        .gap(14.)
        .child(anchor)
        .children(overlay)
}

fn layout(model: &Args<'_>, component: &str, width: f32) -> Node {
    let amount: f32 = knob(model, "gap").parse().unwrap_or(12.);
    let align = match knob(model, "align") {
        "start" => Align::Start,
        "center" => Align::Center,
        "end" => Align::End,
        _ => Align::Stretch,
    };
    let tile = |value, height, width| {
        Node::column()
            .height(height)
            .width(width)
            .padding(8.)
            .radius(6.)
            .background_role(AccentSoft)
            .child(text(value, 15., Accent))
    };
    let width = width.min(320.);
    let tile_width = ((width - 20. - 2. * amount) / 3.).clamp(28., 76.);
    let node = match component {
        "row" => Node::row()
            .direction(if on(model, "reverse") {
                Direction::RowReverse
            } else {
                Direction::Row
            })
            .height(64.)
            .children([
                tile("A", 32., tile_width),
                tile("B", 50., tile_width),
                tile("C", 40., tile_width),
            ]),
        "grid" => Node::grid()
            .columns(
                (0..knob(model, "columns")
                    .parse::<usize>()
                    .unwrap_or(2)
                    .clamp(1, 4))
                    .map(|_| Track::Fr(1.0)),
            )
            .children([
                tile("A", 38., 72.),
                tile("B", 38., 72.),
                tile("C", 38., 72.),
            ]),
        "stack" => Node::stack()
            .height(110.)
            .child(
                Node::column()
                    .padding(6.)
                    .child(tile("A", 48., 104.).background_role(Control)),
            )
            .child(
                Node::column()
                    .padding_xy(15. + amount, 16. + amount)
                    .child(tile("B", 48., 104.)),
            ),
        "spacer" => Node::row()
            .align(Align::Center)
            .child(tile("A", 38., 68.))
            .child(Node::spacer().width(amount))
            .child(tile("B", 38., 68.)),
        _ => Node::column()
            .direction(if on(model, "reverse") {
                Direction::ColumnReverse
            } else {
                Direction::Column
            })
            .children([
                tile("A", 38., 72.),
                tile("B", 38., 102.),
                tile("C", 38., 62.),
            ]),
    };
    let node = match component {
        "row" | "column" => node.align(align).gap(amount),
        "grid" => node.gap(amount),
        _ => node,
    };
    Node::column()
        .width(width)
        .padding(10.)
        .background_role(FieldColor)
        .border_role(Border)
        .radius(8.)
        .child(node)
}

fn shared_story(component: &str) -> Option<&'static str> {
    match component {
        "table" => Some("/table/"),
        "navigation-stack" => Some("/navigation/"),
        "palette" => Some("/semantic-tokens/"),
        "sticky-sidebar" => Some("/sticky-sidebar/"),
        "adaptive-layout" => Some("/adaptive-layout/"),
        "media-panel" => Some("/media-panel/"),
        _ => None,
    }
}

fn uses_sandbox(component: &str) -> bool {
    matches!(
        component,
        "slot" | "title-bar" | "window-button" | "menu-bar-extra" | "app-link"
    )
}

pub(super) fn view(model: &Args<'_>, view: &View, width: f32) -> Node {
    let component = model.slug;
    if !model.scoped
        && let Some(path) = shared_story(component)
        && let Some(story) = catalog::find(path, Platform::Web)
    {
        let view = View {
            window: view.window,
            route: path.into(),
        };
        return Node::column().gap(12.0).children(catalog::render(
            &story,
            &StoryView {
                model: model.model,
                view: &view,
                base: "/playground/",
                platform: Platform::Web,
                path,
            },
        ));
    }
    let active = choice(model, "checked") == CheckState::Checked;
    let count = model.runtime("count").parse::<i64>().unwrap_or(0);
    let size: f32 = knob(model, "scale").parse().unwrap_or(20.);
    match component {
        "button" => press_sample(styled_button(model), count, on(model, "wide")),
        "button-group" => press_sample(
            ButtonGroup::new([
                group_button(
                    model,
                    model.node_key(140),
                    "Previous",
                    ffcrate::BuiltinIcon::ArrowLeft,
                ),
                group_button(
                    model,
                    model.node_key(141),
                    "Next",
                    ffcrate::BuiltinIcon::ArrowRight,
                ),
            ]),
            count,
            false,
        ),
        "pressable" => {
            let mut target = Node::pressable()
                .key(model.node_key(PRESS_KEY))
                .action(PRESS)
                .enabled(!on(model, "disabled"))
                .padding(11.)
                .radius(8.)
                .background_role(AccentSoft)
                .child(title(label_of(model, "Press"), 16.));
            if on(model, "ripple") {
                target = target.classes(ffcrate::classes!("ripple"));
            }
            press_sample(
                applied_color(target, knob(model, "background"), false),
                count,
                false,
            )
        }
        "progress" => progress(model),
        "skeleton" if knob(model, "loading") != "off" => Node::column()
            .gap(12.)
            .align(Align::Center)
            .children([180., 142., 106.].map(|w| Node::skeleton().width(w).height(size))),
        "skeleton" => {
            surface()
                .child(title("Project Atlas", 17.))
                .child(text("Report loaded", 13., Positive))
        }
        "disclosure" => ffcrate::Disclosure::new(
            model.node_key(SAMPLE),
            model.node_key(SAMPLE + 4),
            PRESS,
            label_of(model, "Project details"),
            text("Updates and review notes.", 14.0, Secondary),
        )
        .open(is_open(model))
        .enabled(!on(model, "disabled"))
        .into(),
        "field" | "input" | "text-area" | "rich-editor" => field(model, component),
        "form" => Node::form()
            .action(PRESS)
            .gap(12.)
            .child(field(model, component))
            .child(Button::new(model.node_key(PRESS_KEY), PRESS, "sending"))
            .child(text(format!("Submitted: {count}"), 13., Muted)),
        "checkbox" => Checkbox::new(
            model.node_key(SAMPLE),
            PRESS,
            label_of(model, "Verified"),
            choice(model, "state"),
        )
        .enabled(!on(model, "disabled"))
        .into(),
        "radio" => Radio::new(
            model.node_key(SAMPLE),
            PRESS,
            label_of(model, "Completed"),
            active,
        )
        .enabled(!on(model, "disabled"))
        .into(),
        "radio-group" => RadioGroup::new(
            model.node_key(305),
            "Indicator",
            [
                Radio::new(
                    model.node_key(306),
                    PRESS,
                    "Completed",
                    radio_value(model) != "307",
                )
                .enabled(!on(model, "disabled")),
                Radio::new(
                    model.node_key(307),
                    PRESS,
                    "Pending",
                    radio_value(model) == "307",
                )
                .enabled(!on(model, "disabled")),
            ],
        )
        .into(),
        "switch" => Switch::new(
            model.node_key(SAMPLE),
            PRESS,
            label_of(model, "Showing the assessment"),
            active,
        )
        .enabled(!on(model, "disabled"))
        .into(),
        "select" => make_select(model, &projects()).render(&SelectState::load(
            model.model,
            view.window,
            model.node_key(SAMPLE),
        )),
        "popup" | "dialog" | "tooltip" | "popover" | "portal" => layer(model, component),
        "column" | "row" | "grid" | "stack" | "spacer" => layout(model, component, width),
        "text" => text(label_of(model, "Project report"), size, Text).bold(on(model, "bold")),
        "image" => Node::picture()
            .src(model.model.get("image"))
            .height(knob(model, "height").parse().unwrap_or(200.0))
            .radius(8.)
            .background_role(FieldColor)
            .fit(match knob(model, "fit") {
                "cover" => ImageFit::Cover,
                "stretch" => ImageFit::Stretch,
                _ => ImageFit::Contain,
            }),
        "icon" => (if knob(model, "glyph") == "arrow" {
            Node::icon(NavIcon::ArrowRight)
        } else {
            Node::icon(ControlIcon::Checkmark)
        })
        .icon_size(match knob(model, "size") {
            "xs" => IconSize::Xs,
            "s" => IconSize::S,
            "l" => IconSize::L,
            "xl" => IconSize::Xl,
            _ => IconSize::M,
        })
        .color_role(if on(model, "positive") {
            Positive
        } else {
            Accent
        }),
        "scroll-view" | "flash-list" | "virtual-rows" => {
            let n = knob(model, "rows")
                .parse::<u64>()
                .unwrap_or(35)
                .clamp(1, 100);
            let rows = || (1..=n).map(|i| surface().child(text(format!("Row {i:02}"), 13., Text)));
            let list = match component {
                "flash-list" => Node::flash_list()
                    .key(model.node_key(SAMPLE))
                    .items((1..=n).map(|i| FlashItem::new(i, format!("Project {i:02}"), "Done"))),
                "virtual-rows" => Node::virtual_rows()
                    .key(model.node_key(SAMPLE))
                    .row_height(54.)
                    .children(rows()),
                _ => Node::scroll_view()
                    .key(model.node_key(SAMPLE))
                    .gap(6.)
                    .children(rows()),
            };
            list.height(knob(model, "height").parse().unwrap_or(220.0))
        }
        "gesture-detector" => Node::detector()
            .key(model.node_key(SAMPLE))
            .action(CHANGE)
            .gestures(match knob(model, "gesture") {
                "pan" => Gesture::PAN,
                "pinch" => Gesture::PINCH,
                "long" => Gesture::LONG_PRESS,
                _ => Gesture::TAP,
            })
            .height(knob(model, "height").parse().unwrap_or(184.0))
            .padding(18.)
            .gap(8.)
            .radius(12.)
            .background_role(AccentSoft)
            .child(title("Area of gesture", 17.))
            .child(text(model.current("text", "draft"), 13., Accent)),
        "backdrop-blur" => Node::stack()
            .height(210.)
            .child(
                Node::picture()
                    .src(model.model.get("image"))
                    .fit(ImageFit::Cover),
            )
            .child(
                Node::column().padding(25.).align(Align::Center).child(
                    surface()
                        .backdrop_blur(knob(model, "blur").parse().unwrap_or(12.))
                        .background(ffcrate::Color::rgba(42, 63, 83, 112))
                        .child(text("Half transparent layer", 16., Text)),
                ),
            ),
        "markdown" => {
            let markdown = if !model.scoped && model.current("text", "draft").is_empty() {
                "**Project Atlas** · activity summary"
            } else {
                model.current("text", "draft")
            };
            Node::column()
                .gap(12.)
                .child(
                    Field::new(model.node_key(SAMPLE), CHANGE, "Markdown")
                        .multiline()
                        .value(markdown),
                )
                .child(
                    Node::text_area()
                        .key(model.node_key(280))
                        .height(90.)
                        .document(RichDocument::from_markdown(markdown)),
                )
        }
        "context-menu" => Node::column()
            .height(190.)
            .padding(15.)
            .background_role(AccentSoft)
            .context_menu(ffcrate::ContextMenu::new([
                ffcrate::MenuItem::action(label_of(model, "Updated"), PRESS)
                    .enabled(!on(model, "disabled")),
                ffcrate::MenuItem::action("Close", CLOSE),
            ]))
            .child(title("Press the right button.", 17.))
            .child(text(format!("Actions: {count}"), 13., Muted)),
        "link" => Node::link()
            .key(model.node_key(PRESS_KEY))
            .action(PRESS)
            .href(GUIDE)
            .child(text(label_of(model, "The launch guide"), 17., Accent)),
        "sticky-sidebar" | "table" | "navigation-stack" | "palette" => {
            examples::render(model.model, view, component)
        }
        "bottom-sheet" => super::sheet::view(model),
        component if uses_sandbox(component) => examples::render(model.model, view, component),
        _ => Node::label().text("Example unavailable"),
    }
}

fn is_open(model: &Args<'_>) -> bool {
    if model.scoped {
        model.current("open", "open") == "on"
    } else {
        model.runtime("open") == "yes"
    }
}

fn radio_value<'a>(model: &Args<'a>) -> &'a str {
    if model.scoped {
        model.current("last-radio", "selected-option")
    } else {
        model.runtime("last-radio")
    }
}

pub(super) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
    component: &str,
) -> bool {
    let args = Args::for_action(model, action, component);
    if component == "bottom-sheet" {
        return super::sheet::update(model, action);
    }
    if uses_sandbox(component)
        || (args.scoped
            && matches!(
                component,
                "sticky-sidebar" | "table" | "navigation-stack" | "palette"
            ))
    {
        return examples::update(model, action, commands, component);
    }
    if !args.scoped
        && let Some(path) = shared_story(component)
    {
        let mut action = action.clone();
        action.route = path.into();
        Gallery.update(model, &action, commands);
        return true;
    }
    if action.id == OPTION && component == "select" {
        let key = args.node_key(SAMPLE);
        let mut state = SelectState::load(model, action.window, key);
        if make_select(&args, &projects()).update(&mut state, action, commands) {
            state.store(model, action.window, key);
            return true;
        }
        return false;
    }
    match (action.id, action.kind) {
        (PRESS, ActionKind::Press) if component == "link" => {
            if !action.route.starts_with('/') {
                commands.push(WindowCommand::OpenBrowser(GUIDE.into()));
            }
        }
        (PRESS, ActionKind::Press | ActionKind::ItemPress | ActionKind::Submit) => {
            let count = args.runtime("count").parse::<i64>().unwrap_or(0);
            let count_key = args.runtime_key("count");
            let open_key = args.runtime_key("open");
            let now_open = is_open(&args);
            let new_open = match (args.scoped, now_open) {
                (true, false) => ":on",
                (true, true) => ":off",
                (false, false) => "yes",
                (false, true) => "",
            };
            let choice_name = if component == "checkbox" {
                "state"
            } else {
                "checked"
            };
            let checked = choice(&args, choice_name) == CheckState::Checked;
            let value = match (args.scoped, checked) {
                (true, false) => ":on",
                (true, true) => ":off",
                (false, false) => "on",
                (false, true) => "off",
            };
            let revision = model
                .get(&format!("knob-revision:{choice_name}"))
                .to_owned();
            let (radio_key, radio) = if args.scoped {
                (
                    args.runtime_key("last-radio"),
                    if action.target == args.node_key(307) {
                        ":307"
                    } else {
                        ":306"
                    }
                    .to_owned(),
                )
            } else {
                (args.runtime_key("last-radio"), action.target.to_string())
            };
            let choice_key = args.runtime_key("choice");
            let revision_key = args.runtime_key("choice-revision");
            model.set(count_key, count.saturating_add(1).to_string());
            model.set(open_key, new_open);
            model.set(radio_key, radio);
            model.set(choice_key, value);
            model.set(revision_key, revision);
        }
        (CLOSE, ActionKind::Press) => {
            model.set(
                args.runtime_key("open"),
                if args.scoped { ":off" } else { "" },
            );
        }
        (CHANGE, ActionKind::Change) => {
            let value = if args.scoped {
                format!(":{}", action.value)
            } else {
                action.value.clone()
            };
            model.set(args.runtime_key("text"), value);
        }
        (
            CHANGE,
            ActionKind::PanMove | ActionKind::Pinch | ActionKind::Press | ActionKind::LongPress,
        ) => {
            let prefix = if args.scoped { ":" } else { "" };
            model.set(
                args.runtime_key("text"),
                format!(
                    "{prefix}{:?} · {:.0}, {:.0}",
                    action.kind, action.position.x, action.position.y,
                ),
            );
        }
        _ => return false,
    }
    true
}

pub(super) fn sync_select_open(model: &mut Model, action: &Action, value: &str) {
    let args = Args::for_action(model, action, "select");
    let key = args.node_key(SAMPLE);
    let mut state = SelectState::load(model, action.window, key);
    if (value == "on") == state.is_open() {
        return;
    }
    if value == "on" {
        make_select(&args, &projects()).update(
            &mut state,
            &Action::new(key, OPTION, ActionKind::Press),
            &mut Vec::new(),
        );
    } else {
        state.close();
    }
    state.store(model, action.window, key);
}

pub(super) fn select_open(args: &Args<'_>) -> &'static str {
    let key = args.node_key(SAMPLE);
    if SelectState::load(args.model, args.window, key).is_open() {
        "on"
    } else {
        "off"
    }
}

pub(super) fn reset_select(model: &mut Model, window: u64) {
    let key = super::identity("select").rotate_left(11) ^ SAMPLE;
    SelectState::default().store(model, window, key);
}
