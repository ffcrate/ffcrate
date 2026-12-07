use ffcrate::{
    Action, ActionKind, Align, Axis, Color, ColorRole, Edges, Hue, Model, Node, ScrollEdgeFade,
    Semantic, Theme, Track, WindowCommand, component,
};

use crate::{
    Border, Field, Muted, Positive, Surface, Text, appearance, button, field, label, title,
};

const SHADE: u64 = 7400;
const ROLE: u64 = 7800;
const COPY_SHADE_HEX: u64 = 7980;
const COPY_SHADE_CLASS: u64 = 7981;
const PRIMARY: u64 = 7983;
const SECONDARY: u64 = 7984;
const FIELD: u64 = 7985;
const COPY_ROLE_HEX: u64 = 7986;
const COPY_ROLE_CLASS: u64 = 7987;
const WHITE: usize = Hue::ALL.len() * Hue::STEPS.len();
const BLACK: usize = WHITE + 1;

#[component]
#[allow(non_snake_case)]
pub(crate) fn ColorScales(model: &Model) -> Node {
    let (hue, step) = selected_shade(model);
    let summary = format!("{} · {}", shade_class(hue, step), hex(hue.color(step)));
    let scales = Node::scroll_view()
        .key(7979)
        .accessible_name("Color scales")
        .height(470.0)
        .gap(12.0)
        .content_padding(Edges::all(3.0))
        .scroll_edge_fade(ScrollEdgeFade::new(13.0))
        .children(
            Hue::BRAND
                .into_iter()
                .chain(Hue::ALL.into_iter().filter(|hue| !Hue::BRAND.contains(hue)))
                .map(|scale| scale_row(scale, (hue, step))),
        );
    Node::column()
        .gap(8.0)
        .child(toolbar(summary, COPY_SHADE_HEX, COPY_SHADE_CLASS))
        .children(message(model, "colors:shade-message"))
        .child(scales)
}

#[component]
#[allow(non_snake_case)]
pub(crate) fn SemanticPalette(model: &Model) -> Node {
    let theme = appearance::theme(model);
    let role = selected_role(model);
    let (hue, step) = role.shade(theme);
    let active_theme = if theme == Theme::Light {
        "Light"
    } else {
        "Dark"
    };
    let summary = format!(
        "{active_theme} · {} → {} · {}",
        role_class(role),
        shade_name(hue, step),
        hex(role.resolve(theme))
    );
    Node::column()
        .gap(8.0)
        .child(toolbar(summary, COPY_ROLE_HEX, COPY_ROLE_CLASS))
        .children(message(model, "colors:role-message"))
        .child(
            Node::scroll_view()
                .key(7978)
                .accessible_name("Semantic palette")
                .height(416.0)
                .gap(5.0)
                .content_padding(Edges::all(3.0))
                .scroll_edge_fade(ScrollEdgeFade::new(13.0))
                .children(ColorRole::ALL.into_iter().map(|entry| {
                    Node::pressable()
                        .key(ROLE + entry as u64)
                        .action(ROLE + entry as u64)
                        .accessible_name(role_class(entry))
                        .selected(entry == role)
                        .padding(7.0)
                        .radius(7.0)
                        .background_role(Surface)
                        .border_role(if entry == role {
                            ColorRole::Focus
                        } else {
                            Border
                        })
                        .child(
                            Node::grid()
                                .accessible_name("Token and theme shades")
                                .columns([Track::Fr(0.72), Track::Fr(1.0), Track::Fr(1.0)])
                                .gap(6.0)
                                .children([
                                    label(role_class(entry), 13.0, Text).bold(true).wrap(true),
                                    role_sample(entry, Theme::Light, "Light"),
                                    role_sample(entry, Theme::Dark, "Dark"),
                                ]),
                        )
                })),
        )
        .child(
            Node::column()
                .gap(9.0)
                .padding(14.0)
                .radius(9.0)
                .background_role(Surface)
                .border_role(Border)
                .child(title("Component preview", 17.0))
                .child(Node::row().gap(7.0).children([
                    button("Primary", PRIMARY, true),
                    button("Secondary", SECONDARY, false),
                ]))
                .child(field(
                    model.get("colors:field"),
                    "Type to try the field",
                    FIELD,
                    FIELD,
                    false,
                )),
        )
}

fn scale_row(hue: Hue, selection: (Hue, u16)) -> Node {
    Node::column()
        .gap(4.0)
        .child(label(hue.name(), 12.0, Text).bold(true))
        .child(
            Node::grid()
                .columns(vec![Track::Fr(1.0); hue.steps().len()])
                .gap(4.0)
                .children(hue.steps().iter().map(|&step| {
                    let color = hue.color(step);
                    let action = SHADE + shade_index(hue, step) as u64;
                    Node::pressable()
                        .key(action)
                        .action(action)
                        .accessible_name(format!("{} {}", shade_class(hue, step), hex(color)))
                        .selected((hue, step) == selection)
                        .axis(Axis::Vertical)
                        .align(Align::Stretch)
                        .height(46.0)
                        .padding(4.0)
                        .gap(3.0)
                        .radius(7.0)
                        .background_role(Surface)
                        .border_role(if (hue, step) == selection {
                            ColorRole::Focus
                        } else {
                            Border
                        })
                        .child(Node::column().height(22.0).background(color).radius(4.0))
                        .child(label(step.to_string(), 10.0, Muted))
                })),
        )
}

fn role_sample(role: ColorRole, theme: Theme, name: &str) -> Node {
    let (hue, step) = role.shade(theme);
    let color = role.resolve(theme);
    Node::row()
        .theme(theme)
        .align(Align::Center)
        .gap(6.0)
        .padding(6.0)
        .radius(5.0)
        .background_role(Field)
        .child(
            Node::spacer()
                .width(19.0)
                .height(21.0)
                .radius(3.0)
                .background_role(role)
                .border_role(Border),
        )
        .child(
            Node::column()
                .gap(2.0)
                .flex(1.0)
                .child(label(format!("{name} · {}", shade_name(hue, step)), 11.0, Text).wrap(true))
                .child(label(hex(color), 10.0, Muted)),
        )
}

fn toolbar(summary: String, copy_hex: u64, copy_class: u64) -> Node {
    Node::row()
        .align(Align::Center)
        .gap(7.0)
        .padding(10.0)
        .radius(8.0)
        .background_role(Field)
        .child(label(summary, 13.0, Text).wrap(true).flex(1.0))
        .children([
            button("Copy HEX", copy_hex, false),
            button("Copy class", copy_class, false),
        ])
}

fn message(model: &Model, key: &str) -> Option<Node> {
    let value = model.get(key);
    (!value.is_empty()).then(|| label(value, 12.0, Positive).semantic(Semantic::Status))
}

fn shade_index(hue: Hue, step: u16) -> usize {
    match step {
        0 => WHITE,
        1000 => BLACK,
        _ => hue as usize * Hue::STEPS.len() + Hue::STEPS.iter().position(|&s| s == step).unwrap(),
    }
}

fn shade_at(index: usize) -> Option<(Hue, u16)> {
    match index {
        WHITE => Some((Hue::Neutral, 0)),
        BLACK => Some((Hue::Neutral, 1000)),
        _ => {
            let hue = Hue::ALL.get(index / Hue::STEPS.len())?;
            Some((*hue, Hue::STEPS[index % Hue::STEPS.len()]))
        }
    }
}

fn selected_shade(model: &Model) -> (Hue, u16) {
    model
        .get("colors:shade")
        .parse()
        .ok()
        .and_then(shade_at)
        .unwrap_or((Hue::Steel, 700))
}

fn selected_role(model: &Model) -> ColorRole {
    ColorRole::ALL
        .into_iter()
        .find(|role| role.name() == model.get("colors:role"))
        .unwrap_or(ColorRole::Accent)
}

fn shade_name(hue: Hue, step: u16) -> String {
    format!("{}-{step}", hue.name())
}

fn shade_class(hue: Hue, step: u16) -> String {
    format!("bg-{}", shade_name(hue, step))
}

fn role_class(role: ColorRole) -> String {
    use ColorRole::*;
    let prefix = match role {
        Border | Focus | InspectOutline => "border-",
        Text | Secondary | Muted | OnAccent | Positive | Info | Danger => "text-",
        Ripple => "",
        _ => "bg-",
    };
    format!("{prefix}{}", role.name())
}

fn hex(c: Color) -> String {
    if c.a == 255 {
        format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
    } else {
        format!("#{:02X}{:02X}{:02X}{:02X}", c.r, c.g, c.b, c.a)
    }
}

pub(crate) fn update(
    model: &mut Model,
    action: &Action,
    commands: &mut Vec<WindowCommand>,
) -> bool {
    if (action.id, action.kind) == (FIELD, ActionKind::Change) {
        model.set("colors:field", &action.value);
        return true;
    }
    if action.kind != ActionKind::Press {
        return false;
    }
    match action.id {
        COPY_SHADE_HEX | COPY_SHADE_CLASS => {
            let (hue, step) = selected_shade(model);
            let value = if action.id == COPY_SHADE_HEX {
                hex(hue.color(step))
            } else {
                shade_class(hue, step)
            };
            copy(model, "colors:shade-message", value, commands);
        }
        COPY_ROLE_HEX | COPY_ROLE_CLASS => {
            let role = selected_role(model);
            let value = if action.id == COPY_ROLE_HEX {
                hex(role.resolve(appearance::theme(model)))
            } else {
                role_class(role)
            };
            copy(model, "colors:role-message", value, commands);
        }
        PRIMARY | SECONDARY => model.set(
            "colors:role-message",
            if action.id == PRIMARY {
                "Primary pressed"
            } else {
                "Secondary pressed"
            },
        ),
        id if (SHADE..=SHADE + BLACK as u64).contains(&id) => {
            model.set("colors:shade", (id - SHADE).to_string());
            model.set("colors:shade-message", "");
        }
        id if (ROLE..ROLE + ColorRole::ALL.len() as u64).contains(&id) => {
            model.set("colors:role", ColorRole::ALL[(id - ROLE) as usize].name());
            model.set("colors:role-message", "");
        }
        _ => return false,
    }
    true
}

fn copy(model: &mut Model, key: &str, value: String, commands: &mut Vec<WindowCommand>) {
    model.set(key, format!("Copied {value}"));
    commands.push(WindowCommand::CopyText(value));
}
