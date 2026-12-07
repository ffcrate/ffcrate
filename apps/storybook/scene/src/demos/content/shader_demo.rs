use ffcrate::{
    Action, ActionKind, Align, Animate, Basis, BuiltinIcon, Color, ColorToken, Cursor,
    Distribution, FlexWrap, IconSize, Model, Node, Property, Semantic, StyleRule, Transition, When,
    shader::{Effect, Material},
};

use crate::{
    button, caption, card,
    catalog::{Platform, StoryView},
    title,
};

const SELECT: u64 = 253_100;
const TOGGLE_MOTION: u64 = 253_104;
const PANEL_TEXT: Color = Color::rgb(245, 249, 255);
const PANEL_CAPTION: Color = Color::rgb(200, 213, 239);

struct Sample {
    effect: Effect,
    name: &'static str,
    description: &'static str,
    primary: [f32; 4],
    secondary: [f32; 4],
    fallback: Color,
}

impl Sample {
    fn material(&self, strength: f32, animated: bool) -> Material {
        Material::new(self.effect, self.primary, self.secondary)
            .strength(strength)
            .speed(if animated { 1.0 } else { 0.0 })
    }
}

const SAMPLES: [Sample; 4] = [
    Sample {
        effect: Effect::Sheen,
        name: "Sheen",
        description: "A strand of light runs across the material.",
        primary: [0.23, 0.12, 0.48, 1.0],
        secondary: [0.78, 0.39, 0.95, 1.0],
        fallback: Color::rgb(71, 42, 133),
    },
    Sample {
        effect: Effect::Orbits,
        name: "Orbits",
        description: "Elliptical rings turn around a soft point of light.",
        primary: [0.10, 0.07, 0.27, 1.0],
        secondary: [0.72, 0.42, 0.97, 1.0],
        fallback: Color::rgb(48, 28, 94),
    },
    Sample {
        effect: Effect::Aurora,
        name: "Aurora",
        description: "Bands of green light flow into deep blue.",
        primary: [0.04, 0.12, 0.27, 1.0],
        secondary: [0.16, 0.76, 0.62, 1.0],
        fallback: Color::rgb(15, 67, 83),
    },
    Sample {
        effect: Effect::Glass,
        name: "Glass",
        description: "Reflections move along a tinted surface.",
        primary: [0.12, 0.22, 0.44, 0.84],
        secondary: [0.46, 0.79, 0.96, 1.0],
        fallback: Color::rgb(48, 82, 130),
    },
];

fn state(window: u64, suffix: &str) -> String {
    format!("shaders:{window}:{suffix}")
}

fn light_border(when: When, alpha: u8) -> StyleRule {
    StyleRule::paint(
        when,
        Property::Border,
        ColorToken::Solid(Color::rgba(226, 239, 255, alpha)),
    )
}

fn material_button(index: usize, sample: &Sample, selected: bool, animated: bool) -> Node {
    let id = SELECT + index as u64;
    let icon = if selected {
        BuiltinIcon::Check
    } else {
        BuiltinIcon::ArrowRight
    };
    Node::pressable()
        .key(id)
        .action(id)
        .accessible_name(format!("Select {}", sample.name))
        .selected(selected)
        .height(49.0)
        .padding_xy(14.0, 0.0)
        .gap(9.0)
        .align(Align::Center)
        .justify_content(Distribution::SpaceBetween)
        .flex_grow(1.0)
        .flex_basis(Basis::Pixels(127.0))
        .radius(11.0)
        .background(sample.fallback)
        .shader_background(sample.material(if selected { 0.9 } else { 0.58 }, selected && animated))
        .cursor(Cursor::Pointer)
        .ripple(Color::rgba(255, 255, 255, 87))
        .classes([
            light_border(When::ALWAYS, if selected { 218 } else { 70 }),
            light_border(When::HOVER, 244),
            light_border(When::FOCUS, 244),
            StyleRule::number(When::PRESSED, Property::Opacity, 0.76),
        ])
        .transition(Transition::new(Animate::Opacity, 120))
        .child(title(sample.name, 15.0).color(PANEL_TEXT))
        .child(icon.render(IconSize::S).color(PANEL_TEXT))
}

fn specimen(sample: &Sample, selected: bool, animated: bool) -> Node {
    Node::column()
        .height(188.0)
        .justify_content(Distribution::End)
        .padding(12.0)
        .flex_grow(1.0)
        .flex_basis(Basis::Pixels(205.0))
        .radius(15.0)
        .background(sample.fallback)
        .shader_background(sample.material(if selected { 1.0 } else { 0.77 }, animated))
        .border(Color::rgba(218, 232, 255, if selected { 214 } else { 83 }))
        .child(
            Node::column()
                .gap(5.0)
                .padding_xy(11.0, 9.0)
                .radius(9.0)
                .background(Color::rgba(14, 19, 43, 205))
                .child(title(sample.name, 16.0).color(PANEL_TEXT))
                .child(caption(sample.description).color(PANEL_CAPTION)),
        )
}

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let window = cx.view.window;
    let selected = (cx.model.number(&state(window, "selected")) as usize).min(SAMPLES.len() - 1);
    let native = cx.platform != Platform::Web;
    let animated = native && cx.model.get(&state(window, "still")) != "yes";
    let buttons = SAMPLES
        .iter()
        .enumerate()
        .map(|(index, sample)| material_button(index, sample, selected == index, animated));
    let panels = SAMPLES
        .iter()
        .enumerate()
        .skip(1)
        .map(|(index, sample)| specimen(sample, selected == index, animated));
    let playback = native.then(|| {
        Node::row().child(button(
            if animated {
                "Show still frame"
            } else {
                "Animate materials"
            },
            TOGGLE_MOTION,
            false,
        ))
    });

    vec![
        card(
            "Material buttons",
            "Hover over a button to see its edge, then press it to highlight that material.",
            Node::column()
                .gap(11.0)
                .child(
                    Node::row()
                        .gap(8.0)
                        .flex_wrap(FlexWrap::Wrap)
                        .children(buttons),
                )
                .child(
                    caption(format!(
                        "{} · {}",
                        SAMPLES[selected].name, SAMPLES[selected].description,
                    ))
                    .semantic(Semantic::Status),
                ),
        ),
        card(
            if native {
                "Moving surfaces"
            } else {
                "Material palettes"
            },
            if native {
                "Compare Orbits, Aurora and Glass in motion or as a still frame."
            } else {
                "The HTML renderer displays a static gradient for each material."
            },
            Node::column()
                .gap(12.0)
                .child(
                    Node::row()
                        .gap(9.0)
                        .flex_wrap(FlexWrap::Wrap)
                        .children(panels),
                )
                .children(playback),
        ),
    ]
}

pub(crate) fn update(model: &mut Model, action: &Action) -> bool {
    if action.kind != ActionKind::Press {
        return false;
    }

    if action.id == TOGGLE_MOTION {
        let key = state(action.window, "still");
        let value = if model.get(&key) == "yes" { "" } else { "yes" };
        model.set(key, value);
        return true;
    }

    if let Some(index) = action
        .id
        .checked_sub(SELECT)
        .filter(|index| (*index as usize) < SAMPLES.len())
    {
        model.set(state(action.window, "selected"), index.to_string());
        return true;
    }

    false
}
