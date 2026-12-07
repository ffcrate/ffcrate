use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    11,
    "Colors",
    "Colors",
    "Browse the fixed shades of the FFCrate palette.",
    Shared,
    |cx| vec![crate::colors::ColorScales(cx.model)],
);
