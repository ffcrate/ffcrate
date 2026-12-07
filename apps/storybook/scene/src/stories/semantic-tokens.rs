use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    12,
    "Semantic tokens",
    "Semantic tokens",
    "See the palette shade each role uses in light and dark themes.",
    Shared,
    |cx| vec![crate::colors::SemanticPalette(cx.model)],
);
