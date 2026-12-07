use ffcrate::Color;

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Toggle,
    Choice(&'static [(&'static str, &'static str)]),
    Text,
    Number { min: u16, max: u16 },
    Color,
}

#[derive(Clone, Copy, Debug)]
pub struct Parameter {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub default: &'static str,
}

impl Parameter {
    pub fn validates(self, value: &str) -> bool {
        match self.kind {
            Kind::Toggle => matches!(value, "on" | "off"),
            Kind::Choice(options) => options.iter().any(|(id, _)| *id == value),
            Kind::Text => value.len() <= 256 && !value.contains('\0'),
            Kind::Number { min, max } => value
                .parse::<u16>()
                .is_ok_and(|value| (min..=max).contains(&value)),
            Kind::Color => value.is_empty() || parse_color(value).is_some(),
        }
    }
}

pub fn parse_color(value: &str) -> Option<Color> {
    let hex = value.strip_prefix('#')?;
    let rgb = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(Color::hex(rgb)),
        8 => Some(Color::hex(rgb >> 8).with_alpha(rgb as u8)),
        _ => None,
    }
}

pub struct Preset {
    pub name: &'static str,
    pub args: &'static [(&'static str, &'static str)],
}

const fn text(id: &'static str, label: &'static str, default: &'static str) -> Parameter {
    Parameter {
        id,
        label,
        default,
        kind: Kind::Text,
    }
}

const fn toggle(id: &'static str, label: &'static str, default: bool) -> Parameter {
    Parameter {
        id,
        label,
        default: if default { "on" } else { "off" },
        kind: Kind::Toggle,
    }
}

const fn select(
    id: &'static str,
    label: &'static str,
    default: &'static str,
    choices: &'static [(&'static str, &'static str)],
) -> Parameter {
    Parameter {
        id,
        label,
        default,
        kind: Kind::Choice(choices),
    }
}

const fn number(
    id: &'static str,
    label: &'static str,
    min: u16,
    max: u16,
    default: &'static str,
) -> Parameter {
    Parameter {
        id,
        label,
        default,
        kind: Kind::Number { min, max },
    }
}

const fn color(id: &'static str, label: &'static str) -> Parameter {
    Parameter {
        id,
        label,
        default: "",
        kind: Kind::Color,
    }
}

const SIZE: &[(&str, &str)] = &[
    ("xs", "XS"),
    ("s", "S"),
    ("m", "M"),
    ("l", "L"),
    ("xl", "XL"),
];
const VARIANT: Parameter = select(
    "variant",
    "Variant",
    "primary",
    &[
        ("primary", "Primary"),
        ("secondary", "Secondary"),
        ("outline", "Outline"),
        ("ghost", "Ghost"),
        ("danger", "Danger"),
    ],
);
const DISABLED: Parameter = toggle("disabled", "Disabled", false);
const LOADING: Parameter = toggle("loading", "Loading", false);
const SELECTED: Parameter = toggle("selected", "Selected", false);
const OPEN: Parameter = toggle("open", "Open", false);
const ALIGN: Parameter = select(
    "align",
    "Alignment",
    "stretch",
    &[
        ("stretch", "Stretch"),
        ("start", "Start"),
        ("center", "Center"),
        ("end", "End"),
    ],
);
const PLACEMENT: Parameter = select(
    "placement",
    "Placement",
    "below",
    &[
        ("below", "Below"),
        ("above", "Above"),
        ("left", "Left"),
        ("right", "Right"),
    ],
);
const INPUT: &[Parameter] = &[
    text("label", "Label", "Project note"),
    text("draft", "Value", ""),
    text("placeholder", "Placeholder", "Enter a note"),
    toggle("required", "Required", false),
    toggle("readonly", "Read only", false),
    DISABLED,
    toggle("error", "Invalid", false),
    toggle("help", "Help text", false),
];
const FRAME: &[Parameter] = &[
    color("stage-background", "Preview background"),
    number("stage-padding", "Preview padding", 0, 40, "16"),
];
const WINDOW_MODE: Parameter = select(
    "window-mode",
    "Window state",
    "normal",
    &[
        ("normal", "Restored"),
        ("maximized", "Maximized"),
        ("minimized", "Minimized"),
    ],
);

pub fn specific(slug: &str) -> &'static [Parameter] {
    match slug {
        "button" => {
            const {
                &[
                    text("label", "Label", "Save"),
                    VARIANT,
                    select("size", "Size", "m", SIZE),
                    select(
                        "shape",
                        "Shape",
                        "rounded",
                        &[
                            ("rounded", "Rounded"),
                            ("pill", "Pill"),
                            ("square", "Square"),
                        ],
                    ),
                    select(
                        "icon",
                        "Icon",
                        "none",
                        &[
                            ("none", "None"),
                            ("leading", "Leading"),
                            ("trailing", "Trailing"),
                            ("only", "Icon only"),
                        ],
                    ),
                    DISABLED,
                    LOADING,
                    SELECTED,
                    toggle("wide", "Full width", false),
                    toggle("touch", "Large touch target", false),
                    select(
                        "interaction",
                        "Interaction state",
                        "default",
                        &[
                            ("default", "Default"),
                            ("hover", "Hover"),
                            ("pressed", "Pressed"),
                            ("focus", "Focus"),
                        ],
                    ),
                    color("background", "Button background"),
                    color("foreground", "Button text"),
                ]
            }
        }
        "button-group" => {
            const {
                &[
                    VARIANT,
                    select("size", "Size", "m", SIZE),
                    DISABLED,
                    LOADING,
                    SELECTED,
                ]
            }
        }
        "pressable" => {
            const {
                &[
                    text("label", "Label", "Press"),
                    DISABLED,
                    toggle("ripple", "Ripple", true),
                    color("background", "Surface color"),
                ]
            }
        }
        "field" | "input" | "form" | "text-area" | "rich-editor" => INPUT,
        "select" => {
            const {
                &[
                    toggle("multiple", "Multiple", false),
                    toggle("search", "Searchable", true),
                    toggle("clear", "Clearable", true),
                    DISABLED,
                    OPEN,
                ]
            }
        }
        "checkbox" => {
            const {
                &[
                    text("label", "Label", "Verified"),
                    select(
                        "state",
                        "State",
                        "off",
                        &[("off", "Unchecked"), ("on", "Checked"), ("mixed", "Mixed")],
                    ),
                    DISABLED,
                ]
            }
        }
        "radio" | "switch" => {
            const {
                &[
                    text("label", "Label", "Enabled"),
                    toggle("checked", "Checked", false),
                    DISABLED,
                ]
            }
        }
        "radio-group" => {
            const {
                &[
                    select(
                        "selected-option",
                        "Selected option",
                        "306",
                        &[("306", "Completed"), ("307", "Pending")],
                    ),
                    DISABLED,
                ]
            }
        }
        "progress" => {
            const {
                &[
                    number("value", "Progress (%)", 0, 100, "60"),
                    select("size", "Size", "m", &[("s", "S"), ("m", "M"), ("l", "L")]),
                    toggle("indeterminate", "Indeterminate", false),
                    LOADING,
                    toggle("positive", "Success color", false),
                ]
            }
        }
        "skeleton" => {
            const {
                &[
                    number("scale", "Line height", 8, 36, "16"),
                    toggle("loading", "Loading", true),
                ]
            }
        }
        "disclosure" => const { &[text("label", "Label", "Project details"), OPEN, DISABLED] },
        "popup" => {
            const {
                &[
                    OPEN,
                    PLACEMENT,
                    toggle("passthrough", "Pass outside press through", false),
                ]
            }
        }
        "popover" | "portal" => const { &[OPEN, PLACEMENT] },
        "dialog" => const { &[OPEN, toggle("dismiss", "Dismiss on outside press", true)] },
        "tooltip" => {
            const {
                &[
                    text("label", "Tooltip text", "Items completed"),
                    PLACEMENT,
                    number("delay", "Delay (ms)", 0, 2000, "350"),
                ]
            }
        }
        "column" | "row" => {
            const {
                &[
                    number("gap", "Gap", 0, 36, "12"),
                    ALIGN,
                    toggle("reverse", "Reverse", false),
                ]
            }
        }
        "grid" => {
            const {
                &[
                    number("gap", "Gap", 0, 36, "12"),
                    number("columns", "Columns", 1, 4, "2"),
                ]
            }
        }
        "stack" | "spacer" => const { &[number("gap", "Offset", 0, 36, "12")] },
        "scroll-view" | "flash-list" | "virtual-rows" => {
            const {
                &[
                    number("rows", "Rows", 3, 100, "35"),
                    number("height", "Viewport height", 100, 440, "220"),
                ]
            }
        }
        "sticky-sidebar" => {
            const {
                &[
                    number("rows", "Items", 4, 60, "18"),
                    number("height", "Viewport height", 100, 440, "210"),
                ]
            }
        }
        "table" => {
            const {
                &[
                    number("rows", "Rows", 3, 30, "6"),
                    select(
                        "sort",
                        "Sort",
                        "asc",
                        &[("asc", "Ascending"), ("desc", "Descending")],
                    ),
                ]
            }
        }
        "text" => {
            const {
                &[
                    text("label", "Text", "Project summary"),
                    number("scale", "Text size", 10, 48, "20"),
                    toggle("bold", "Bold", false),
                ]
            }
        }
        "image" => {
            const {
                &[
                    select(
                        "fit",
                        "Fit",
                        "contain",
                        &[
                            ("contain", "Contain"),
                            ("cover", "Cover"),
                            ("stretch", "Stretch"),
                        ],
                    ),
                    number("height", "Height", 90, 420, "200"),
                ]
            }
        }
        "icon" => {
            const {
                &[
                    select(
                        "glyph",
                        "Glyph",
                        "check",
                        &[("check", "Checkmark"), ("arrow", "Arrow")],
                    ),
                    select("size", "Size", "m", SIZE),
                    toggle("positive", "Success color", false),
                ]
            }
        }
        "markdown" => {
            const {
                &[text(
                    "draft",
                    "Markdown source",
                    "**Project Atlas** · Project summary",
                )]
            }
        }
        "gesture-detector" => {
            const {
                &[
                    select(
                        "gesture",
                        "Gesture",
                        "tap",
                        &[
                            ("tap", "Tap"),
                            ("pan", "Pan"),
                            ("pinch", "Pinch"),
                            ("long", "Long press"),
                        ],
                    ),
                    number("height", "Target height", 84, 300, "184"),
                ]
            }
        }
        "navigation-stack" => const { &[text("start", "Root screen title", "Reports")] },
        "slot" => const { &[text("label", "Layout title", "Reports")] },
        "link" | "app-link" => const { &[text("label", "Label", "Open documentation")] },
        "context-menu" => const { &[text("label", "First menu item", "Refresh"), DISABLED] },
        "title-bar" | "window-button" => const { &[WINDOW_MODE] },
        "menu-bar-extra" => const { &[toggle("status-open", "Menu open", false)] },
        "backdrop-blur" => const { &[number("blur", "Blur radius", 0, 36, "12")] },
        "palette" => {
            const {
                &[
                    select(
                        "tone",
                        "Color role",
                        "accent",
                        &[
                            ("accent", "Accent"),
                            ("positive", "Positive"),
                            ("danger", "Danger"),
                        ],
                    ),
                    number("scale", "Swatch height", 20, 90, "36"),
                ]
            }
        }
        "bottom-sheet" => {
            const {
                &[
                    select(
                        "mode",
                        "Presentation",
                        "modal",
                        &[("modal", "Modal"), ("persistent", "Persistent")],
                    ),
                    select(
                        "detent",
                        "Initial snap point",
                        "medium",
                        &[
                            ("compact", "Compact"),
                            ("medium", "Medium"),
                            ("large", "Large"),
                        ],
                    ),
                    toggle("dismiss", "Dismiss on backdrop", true),
                    toggle("drag-dismiss", "Dismiss by dragging", true),
                    toggle("sequential", "Sequential snapping", false),
                ]
            }
        }
        "counter" => {
            const {
                &[
                    number("step", "Step", 1, 25, "1"),
                    number("initial-count", "Starting value", 0, 500, "0"),
                ]
            }
        }
        "handoff-form" => {
            const {
                &[
                    select(
                        "scenario",
                        "Scenario",
                        "blank",
                        &[
                            ("blank", "Blank"),
                            ("filled", "Filled"),
                            ("invalid", "Validation error"),
                        ],
                    ),
                    toggle("readonly", "Read only", false),
                ]
            }
        }
        "chat-composer" => {
            const {
                &[
                    select(
                        "history",
                        "History",
                        "filled",
                        &[("filled", "Sample messages"), ("empty", "New chat")],
                    ),
                    text("draft", "Draft message", ""),
                    number("lines", "Maximum lines", 2, 8, "5"),
                    toggle("readonly", "Read only", false),
                ]
            }
        }
        "activity-table" => {
            const {
                &[
                    number("rows", "Sample rows", 12, 144, "144"),
                    toggle("selectable", "Row selection", true),
                ]
            }
        }
        _ => const { &[] },
    }
}

pub fn fields(slug: &str) -> impl Iterator<Item = Parameter> {
    let frame = if matches!(
        slug,
        "counter" | "handoff-form" | "chat-composer" | "activity-table"
    ) {
        &[][..]
    } else {
        FRAME
    };
    specific(slug).iter().chain(frame).copied()
}

pub fn presets(slug: &str) -> &'static [Preset] {
    match slug {
        "button" => &[
            Preset {
                name: "Primary",
                args: &[],
            },
            Preset {
                name: "Danger",
                args: &[("variant", "danger"), ("label", "Delete")],
            },
            Preset {
                name: "Loading",
                args: &[("loading", "on"), ("label", "Saving…")],
            },
            Preset {
                name: "Icon only",
                args: &[("icon", "only"), ("variant", "outline")],
            },
        ],
        "field" | "input" | "form" | "text-area" | "rich-editor" => &[
            Preset {
                name: "Required",
                args: &[("required", "on"), ("help", "on")],
            },
            Preset {
                name: "Invalid",
                args: &[("error", "on"), ("draft", "Invalid value")],
            },
            Preset {
                name: "Read only",
                args: &[("readonly", "on"), ("draft", "Approved")],
            },
        ],
        "checkbox" => &[
            Preset {
                name: "Unchecked",
                args: &[],
            },
            Preset {
                name: "Checked",
                args: &[("state", "on")],
            },
            Preset {
                name: "Mixed",
                args: &[("state", "mixed")],
            },
        ],
        "select" => &[
            Preset {
                name: "Single",
                args: &[],
            },
            Preset {
                name: "Multi-select",
                args: &[("multiple", "on")],
            },
            Preset {
                name: "Disabled",
                args: &[("disabled", "on")],
            },
        ],
        "progress" => &[
            Preset {
                name: "60%",
                args: &[],
            },
            Preset {
                name: "Indeterminate",
                args: &[("indeterminate", "on")],
            },
            Preset {
                name: "Complete",
                args: &[("value", "100"), ("positive", "on")],
            },
        ],
        "bottom-sheet" => &[
            Preset {
                name: "Modal",
                args: &[],
            },
            Preset {
                name: "Persistent",
                args: &[("mode", "persistent"), ("detent", "compact")],
            },
            Preset {
                name: "Locked backdrop",
                args: &[("dismiss", "off"), ("detent", "large")],
            },
        ],
        "chat-composer" => &[
            Preset {
                name: "Draft",
                args: &[("draft", "The draft is ready for review.")],
            },
            Preset {
                name: "Read-only draft",
                args: &[("draft", "Project summary approved."), ("readonly", "on")],
            },
        ],
        _ => &[],
    }
}
