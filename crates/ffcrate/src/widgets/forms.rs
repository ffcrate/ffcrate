use alloc::{string::String, vec::Vec};

use crate::{Align, ColorRole, Edges, Node, NodeKind, RichDocument, Semantic, classes};

mod groups;
pub(crate) mod pin;
pub use groups::{GroupWidth, InputGroup, SegmentedOption, SegmentedRadioGroup};
pub use pin::PinInput;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputKind {
    #[default]
    Text,
    Number,
    Date,
    Digits,
    Phone,
    /// Standard single-line input that conceals characters and disables copying.
    Password,
}

/// Intrinsic height limits for a multiline editor. Wrapped lines count as rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextAreaGrowth {
    pub(crate) min_rows: u16,
    pub(crate) max_rows: u16,
    pub(crate) max_height: Option<f32>,
}

impl TextAreaGrowth {
    pub fn new(min_rows: u16, max_rows: u16) -> Self {
        let max_rows = max_rows.max(1);
        Self {
            min_rows: min_rows.clamp(1, max_rows),
            max_rows,
            max_height: None,
        }
    }

    /// Cap the entire control, including its padding, in logical pixels.
    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = (height.is_finite() && height > 0.0).then_some(height);
        self
    }

    pub(crate) fn cap(self, height: f32) -> f32 {
        height.min(self.max_height.unwrap_or(f32::INFINITY))
    }

    pub(crate) fn minimum(self, row_height: f32, insets: f32) -> f32 {
        self.cap(f32::from(self.min_rows) * row_height + insets)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FieldInput {
    pub(crate) kind: InputKind,
    pub(crate) read_only: bool,
    pub(crate) required: bool,
    pub(crate) invalid: bool,
    pub(crate) description: bool,
}

/// A controlled text field with a label, hint or error. The app decides when
/// to accept changes and how to validate its values.
pub struct Field {
    input: Node,
    label: String,
    help: String,
    error: String,
    options: FieldInput,
    custom_padding: bool,
}

impl Field {
    pub fn new(key: u64, action: u64, label: impl Into<String>) -> Self {
        Self {
            input: Node::input()
                .key(key)
                .action(action)
                .height(36.0)
                .padding_xy(10.0, 5.0)
                .background_role(ColorRole::Field)
                .border_role(ColorRole::Border)
                .radius(7.0)
                .font_size(14.0),
            label: label.into(),
            help: String::new(),
            error: String::new(),
            options: FieldInput::default(),
            custom_padding: false,
        }
    }

    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.input = self.input.text(value);
        self
    }

    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.input = self.input.placeholder(text);
        self
    }

    /// Set the height of the editable control in logical pixels. Single-line
    /// fields center their text in the requested height.
    pub fn height(mut self, height: f32) -> Self {
        self.input = self.input.height(height);
        if self.input.kind() == NodeKind::Input && !self.custom_padding {
            let mut padding = self.input.style.padding;
            let line_height = crate::layout::line_height(&self.input);
            let vertical = (self.input.style.height.unwrap_or(0.0) - line_height).max(0.0) / 2.0;
            padding.top = vertical;
            padding.bottom = vertical;
            self.input = self.input.padding_edges(padding);
        }
        self
    }

    pub fn multiline(mut self) -> Self {
        self.input.kind = NodeKind::TextArea;
        self.input = self.input.height(93.0).wrap(true);
        self
    }

    /// Switch to a multiline control that grows until either limit is reached.
    pub fn auto_grow(mut self, growth: TextAreaGrowth) -> Self {
        self.input.kind = NodeKind::TextArea;
        self.input = self.input.auto_grow(growth);
        self
    }

    pub fn padding(self, value: f32) -> Self {
        self.padding_edges(Edges::all(value))
    }

    pub fn padding_xy(self, horizontal: f32, vertical: f32) -> Self {
        self.padding_edges(Edges::axes(horizontal, vertical))
    }

    /// Set padding on the editor itself, independently of the label and hint.
    pub fn padding_edges(mut self, padding: Edges) -> Self {
        self.custom_padding = true;
        self.input = self.input.padding_edges(padding);
        self
    }

    pub fn document(mut self, document: RichDocument) -> Self {
        self.input = self.input.document(document);
        self
    }

    pub fn kind(mut self, kind: InputKind) -> Self {
        self.options.kind = kind;
        self
    }

    /// Set the pointer shape over the editable part of the field.
    pub fn cursor(mut self, cursor: crate::Cursor) -> Self {
        self.input = self.input.cursor(cursor);
        self
    }

    /// Format plain text edits while keeping the caret on the edited slot.
    pub fn mask(mut self, pattern: crate::mask::Pattern<'_>) -> Self {
        self.input.input_mask = Some(pattern.as_str().into());
        self
    }

    pub fn required(mut self, required: bool) -> Self {
        self.options.required = required;
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.options.read_only = read_only;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.input = self.input.enabled(enabled);
        self
    }

    pub fn help(mut self, text: impl Into<String>) -> Self {
        self.help = text.into();
        self
    }

    pub fn error(mut self, text: impl Into<String>) -> Self {
        self.error = text.into();
        self
    }

    pub(crate) fn input_semantic(mut self, semantic: Semantic) -> Self {
        self.input = self.input.semantic(semantic);
        self
    }

    /// Render the editable part by itself in a joined group or custom layout.
    /// The field's label remains as its accessible name.
    pub fn control(mut self) -> Node {
        self.prepare_input(false);
        self.input
    }

    pub(crate) fn control_with_description(mut self) -> (Node, Option<Node>) {
        let description = self.description();
        self.prepare_input(description.is_some());
        (self.input, description)
    }

    fn description(&self) -> Option<Node> {
        let invalid = !self.error.is_empty();
        let description = if invalid { &self.error } else { &self.help };
        (!description.is_empty()).then(|| {
            Node::label()
                .semantic(Semantic::FieldDescription(self.input.key))
                .text(description)
                .font_size(12.0)
                .wrap(true)
                .color_role(if invalid {
                    ColorRole::Danger
                } else {
                    ColorRole::Secondary
                })
        })
    }

    fn prepare_input(&mut self, description: bool) {
        let invalid = !self.error.is_empty();
        self.options.invalid = invalid;
        self.options.description = description;
        if invalid {
            self.input.style.rules.push(crate::StyleRule::paint(
                crate::When::ALWAYS,
                crate::Property::Border,
                crate::ColorToken::Role(ColorRole::Danger),
            ));
        }
        self.input.accessible_name.clone_from(&self.label);
        if self.options.kind == InputKind::Password {
            self.input.kind = NodeKind::Input;
            self.input.document = None;
            self.input.input_mask = None;
            self.input.style.wrap = false;
        }
        if self.input.document.is_none()
            && let Some(mask) = &self.input.input_mask
        {
            self.input.text = crate::mask::Pattern::new(mask).apply(&self.input.text).text;
        }
        self.input.input_options = Some(self.options);
    }
}

impl Node {
    pub(crate) fn masked_input(&self) -> bool {
        self.input_options
            .is_some_and(|field| field.kind == InputKind::Password)
            || matches!(self.semantic, Semantic::PinInput { masked: true, .. })
    }
}

impl From<Field> for Node {
    fn from(mut field: Field) -> Self {
        let key = field.input.key;
        let description = field.description();
        field.prepare_input(description.is_some());
        let mut label = field.label;
        if field.options.required {
            label.push_str(" *");
        }
        Self::column()
            .gap(5.0)
            .child(
                Self::label()
                    .semantic(Semantic::FieldLabelFor(key))
                    .text(label)
                    .font_size(13.0)
                    .bold(true)
                    .color_role(ColorRole::Text),
            )
            .child(field.input)
            .children(description)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckState {
    #[default]
    Unchecked,
    Checked,
    Mixed,
}

impl From<bool> for CheckState {
    fn from(checked: bool) -> Self {
        if checked {
            Self::Checked
        } else {
            Self::Unchecked
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChoiceKind {
    Checkbox,
    Radio,
    Switch,
    Tab,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub(crate) kind: ChoiceKind,
    pub(crate) state: CheckState,
    pub(crate) group: u64,
    pub(crate) tab_stop: bool,
}

pub struct Checkbox(Node);

impl Checkbox {
    pub fn new(
        key: u64,
        action: u64,
        label: impl Into<String>,
        state: impl Into<CheckState>,
    ) -> Self {
        Self(choice(
            key,
            action,
            label.into(),
            state.into(),
            ChoiceKind::Checkbox,
        ))
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.0 = self.0.enabled(enabled);
        self
    }
}

impl From<Checkbox> for Node {
    fn from(control: Checkbox) -> Self {
        control.0
    }
}

pub struct Radio(Node);

impl Radio {
    pub fn new(key: u64, action: u64, label: impl Into<String>, checked: bool) -> Self {
        Self(choice(
            key,
            action,
            label.into(),
            checked.into(),
            ChoiceKind::Radio,
        ))
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.0 = self.0.enabled(enabled);
        self
    }
}

impl From<Radio> for Node {
    fn from(control: Radio) -> Self {
        control.0
    }
}

pub struct RadioGroup(Node);

impl RadioGroup {
    pub fn new(
        key: u64,
        label: impl Into<String>,
        options: impl IntoIterator<Item = Radio>,
    ) -> Self {
        let mut options: Vec<Node> = options.into_iter().map(Node::from).collect();
        group_choices(key, &mut options);
        Self(
            Node::column()
                .key(key)
                .semantic(Semantic::RadioGroup)
                .accessible_name(label)
                .gap(3.0)
                .children(options),
        )
    }
}

pub(crate) fn group_choices(key: u64, options: &mut [Node]) {
    let first = options
        .iter()
        .position(|node| {
            node.enabled
                && node
                    .choice
                    .is_some_and(|choice| choice.state == CheckState::Checked)
        })
        .or_else(|| options.iter().position(|node| node.enabled));
    for (index, node) in options.iter_mut().enumerate() {
        if let Some(choice) = &mut node.choice {
            choice.group = key;
            choice.tab_stop = Some(index) == first;
        }
    }
}

impl From<RadioGroup> for Node {
    fn from(group: RadioGroup) -> Self {
        group.0
    }
}

pub struct Switch(Node);

impl Switch {
    pub fn new(key: u64, action: u64, label: impl Into<String>, checked: bool) -> Self {
        Self(choice(
            key,
            action,
            label.into(),
            checked.into(),
            ChoiceKind::Switch,
        ))
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.0 = self.0.enabled(enabled);
        self
    }
}

impl From<Switch> for Node {
    fn from(control: Switch) -> Self {
        control.0
    }
}

fn choice(key: u64, action: u64, label: String, state: CheckState, kind: ChoiceKind) -> Node {
    let marked = state != CheckState::Unchecked;
    let background = if marked {
        ColorRole::Accent
    } else {
        ColorRole::Control
    };
    let mark = match kind {
        ChoiceKind::Checkbox => Node::row()
            .width(18.0)
            .height(18.0)
            .radius(4.0)
            .background_role(background)
            .border_role(ColorRole::Border)
            .align(Align::Center)
            .child(Node::spacer().flex(1.0))
            .children(
                match state {
                    CheckState::Checked => Some(crate::BuiltinIcon::Check),
                    CheckState::Mixed => Some(crate::BuiltinIcon::Minus),
                    CheckState::Unchecked => None,
                }
                .map(|icon| {
                    icon.render(crate::IconSize::Xs)
                        .color_role(ColorRole::OnAccent)
                }),
            )
            .child(Node::spacer().flex(1.0)),
        ChoiceKind::Radio => Node::column()
            .width(18.0)
            .height(18.0)
            .align(Align::Center)
            .radius(9.0)
            .background_role(ColorRole::Field)
            .border_role(if marked {
                ColorRole::Accent
            } else {
                ColorRole::Border
            })
            .children([
                Node::spacer().flex(1.0),
                Node::spacer()
                    .width(8.0)
                    .height(8.0)
                    .radius(4.0)
                    .background_role(if marked {
                        ColorRole::Accent
                    } else {
                        ColorRole::Field
                    }),
                Node::spacer().flex(1.0),
            ]),
        ChoiceKind::Switch => Node::stack()
            .width(34.0)
            .height(20.0)
            .radius(10.0)
            .background_role(background)
            .child(
                Node::column()
                    .width(14.0)
                    .height(14.0)
                    .radius(7.0)
                    .background_role(if marked {
                        ColorRole::OnAccent
                    } else {
                        ColorRole::Text
                    })
                    .translate(if marked { 17.0 } else { 3.0 }, 3.0)
                    .transition(crate::Transition::new(crate::Animate::TranslateX, 160)),
            ),
        ChoiceKind::Tab => unreachable!("tabs use their own button presentation"),
    };
    let mut node = Node::pressable()
        .key(key)
        .action(action)
        .accessible_name(label.clone())
        .height(34.0)
        .align(Align::Center)
        .padding_xy(7.0, 2.0)
        .gap(8.0)
        .radius(6.0)
        .classes(classes!("ripple hover:bg-control-hover"))
        .child(mark)
        .child(
            Node::label()
                .text(label)
                .font_size(13.0)
                .color_role(ColorRole::Text),
        );
    node.choice = Some(Choice {
        kind,
        state,
        group: 0,
        tab_stop: true,
    });
    node
}
