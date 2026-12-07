use ffcrate::{
    Action, ActionKind, Align, BuiltinIcon, Button, ButtonGroup, ButtonShape, ButtonSize,
    ButtonVariant, Checkbox, ColorRole, Field, IconSize, InputKind, Model, Node, Progress,
    ProgressSize, Radio, RadioGroup, Switch,
};

use crate::{appearance::ControlIcon, card, catalog::StoryView};

const ADVANCE: u64 = 9_001;
const TOGGLE_LOADING: u64 = 9_002;
const CHECK: u64 = 9_003;
const SWITCH: u64 = 9_004;
const RADIO_A: u64 = 9_005;
const RADIO_B: u64 = 9_006;
const FIELD: u64 = 9_007;
const NOTE: u64 = 9_008;

pub(crate) fn story(cx: &StoryView<'_>) -> Vec<Node> {
    let value = progress(cx.model);
    let loading = cx.model.get("controls.loading") == "yes";
    let handoff = cx.model.get("controls.handoff");
    let valid = handoff.is_empty() || handoff.parse::<u32>().is_ok();
    let mut field = Field::new(9_041, FIELD, "Items completed")
        .kind(InputKind::Number)
        .required(true)
        .value(handoff)
        .placeholder("0")
        .help("Enter a whole number.");
    if !valid {
        field = field.error("Enter a whole, non-negative number.");
    }
    let sizes = [
        ButtonSize::Xs,
        ButtonSize::S,
        ButtonSize::M,
        ButtonSize::L,
        ButtonSize::Xl,
    ];
    let sizes = sizes
        .into_iter()
        .zip(["XS", "S", "M", "L", "XL"])
        .enumerate()
        .map(|(index, (size, text))| {
            Button::new(9_010 + index as u64, ADVANCE, text)
                .size(size)
                .into()
        });
    vec![
        card(
            "Button sizes",
            "The five sizes span 22 to 44 logical pixels. Named icon buttons work with the keyboard.",
            Node::column()
                .gap(12.0)
                .child(Node::row().align(Align::Center).gap(9.0).children(sizes))
                .child(
                    Node::row()
                        .gap(10.0)
                        .child(ButtonGroup::new([
                            Button::icon(9_035, ADVANCE, "Arrow left", BuiltinIcon::ArrowLeft),
                            Button::icon(
                                9_036,
                                ADVANCE,
                                "Check",
                                Node::icon(ControlIcon::Checkmark).icon_size(IconSize::M),
                            ),
                            Button::icon(9_037, ADVANCE, "Arrow right", BuiltinIcon::ArrowRight),
                        ]))
                        .child(Button::new(9_038, ADVANCE, "Touch target").touch_target(true)),
                ),
        ),
        card(
            "Progress",
            "Advance the bar or switch on the loading effect used by setup.",
            Node::column()
                .gap(9.0)
                .child(
                    Progress::new(9_020)
                        .label("Measured progress")
                        .value(value as f32 / 100.0)
                        .text(format!("Measured progress · {value}%"))
                        .size(ProgressSize::Large)
                        .loading(loading),
                )
                .child(if loading {
                    Node::column()
                        .gap(7.0)
                        .child(
                            Progress::new(9_021)
                                .text("Waiting for a result")
                                .size(ProgressSize::Small),
                        )
                        .child(Node::skeleton().width(192.0).height(14.0))
                        .child(Node::skeleton().width(121.0).height(10.0))
                } else {
                    Node::spacer()
                })
                .child(
                    Node::row()
                        .align(Align::Center)
                        .gap(7.0)
                        .child(
                            Button::new(9_022, ADVANCE, "Advance")
                                .variant(ButtonVariant::Primary)
                                .loading(loading),
                        )
                        .child(
                            Button::new(9_023, TOGGLE_LOADING, "Loading effect")
                                .variant(ButtonVariant::Outline)
                                .shape(ButtonShape::Pill)
                                .selected(loading),
                        ),
                ),
        ),
        card(
            "Form fields and choices",
            "Try the field error, toggle the controls or use arrow keys inside the radio group.",
            Node::column()
                .gap(12.0)
                .child(field)
                .child(
                    Field::new(9_042, NOTE, "Project note")
                        .multiline()
                        .value(cx.model.get("controls.note")),
                )
                .child(
                    Field::new(9_043, 0, "Workspace")
                        .value("Studio")
                        .read_only(true),
                )
                .child(Checkbox::new(
                    9_044,
                    CHECK,
                    "Review complete",
                    cx.model.get("controls.checked") == "yes",
                ))
                .child(Switch::new(
                    9_045,
                    SWITCH,
                    "Include estimates",
                    cx.model.get("controls.switch") == "yes",
                ))
                .child(
                    Node::label()
                        .text("Result view")
                        .font_size(13.0)
                        .bold(true)
                        .color_role(ColorRole::Text),
                )
                .child(RadioGroup::new(
                    9_046,
                    "Result view",
                    [
                        Radio::new(
                            9_047,
                            RADIO_A,
                            "Completed",
                            cx.model.get("controls.radio") != "down",
                        ),
                        Radio::new(
                            9_048,
                            RADIO_B,
                            "Pending",
                            cx.model.get("controls.radio") == "down",
                        ),
                    ],
                )),
        ),
    ]
}

fn progress(model: &Model) -> i64 {
    model.get("controls.progress").parse().unwrap_or(20)
}

pub(crate) fn update(model: &mut Model, action: &Action) -> bool {
    if action.kind == ActionKind::Change {
        let key = match action.id {
            FIELD => "controls.handoff",
            NOTE => "controls.note",
            _ => return false,
        };
        model.set(key, &action.value);
        return true;
    }
    if action.kind != ActionKind::Press {
        return false;
    }
    match action.id {
        ADVANCE => model.set(
            "controls.progress",
            ((progress(model) + 20) % 120).to_string(),
        ),
        TOGGLE_LOADING => {
            let loading = model.get("controls.loading") == "yes";
            model.set("controls.loading", if loading { "no" } else { "yes" });
        }
        CHECK | SWITCH => {
            let key = if action.id == CHECK {
                "controls.checked"
            } else {
                "controls.switch"
            };
            let checked = model.get(key) == "yes";
            model.set(key, if checked { "no" } else { "yes" });
        }
        RADIO_A | RADIO_B => {
            model.set(
                "controls.radio",
                if action.id == RADIO_A {
                    "production"
                } else {
                    "down"
                },
            );
        }
        _ => return false,
    }
    true
}
