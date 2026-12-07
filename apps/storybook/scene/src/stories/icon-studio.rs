use super::{Availability::Native, Story};

pub(super) const PAGE: Story = Story::new(
    10,
    "Icon Studio",
    "Icon Studio",
    "Compare artwork with the glyph and export a typed Rust icon set.",
    Native,
    |cx| crate::studio::page(cx.model, cx.view),
);
