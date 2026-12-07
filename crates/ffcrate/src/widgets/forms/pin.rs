use alloc::string::String;

use super::{FieldInput, InputKind};
use crate::{Align, ColorRole, Node, Semantic, mask::Pattern};

pub(crate) const PIN_HEIGHT: f32 = 44.0;
pub(crate) const PIN_WIDTH: f32 = 40.0;
pub(crate) const PIN_GAP: f32 = 6.0;
const MAX_LENGTH: u8 = 12;

/// A single editable PIN or verification code with one visual cell per digit.
/// Store the value as a string so leading zeroes survive.
pub struct PinInput(Node, u8, bool);

impl PinInput {
    pub fn new(key: u64, action: u64, name: impl Into<String>, length: u8) -> Self {
        assert_ne!(key, 0, "PinInput requires a stable nonzero key");
        let length = length.clamp(1, MAX_LENGTH);
        Self(
            Node::input()
                .key(key)
                .action(action)
                .accessible_name(name)
                .align_self(Align::Start)
                .width(f32::from(length) * (PIN_WIDTH + PIN_GAP) - PIN_GAP)
                .height(PIN_HEIGHT)
                .font_size(18.0)
                .bold(true)
                .padding(0.0)
                .color_role(ColorRole::Text),
            length,
            false,
        )
    }

    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.0 = self.0.text(value);
        self
    }

    /// Visually mask the digits and disable copying the selection.
    pub fn masked(mut self, masked: bool) -> Self {
        self.2 = masked;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.0 = self.0.enabled(enabled);
        self
    }
}

impl From<PinInput> for Node {
    fn from(PinInput(mut input, length, masked): PinInput) -> Self {
        let pattern = Pattern::new(&"000000000000"[..usize::from(length)]);
        input.text = pattern.apply(&input.text).text;
        input.input_mask = Some(pattern.as_str().into());
        input.input_options = Some(FieldInput {
            kind: InputKind::Digits,
            ..FieldInput::default()
        });
        input.semantic(Semantic::PinInput { length, masked })
    }
}
