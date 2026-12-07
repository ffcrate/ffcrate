use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    29,
    "Adaptive layout",
    "Adaptive layout",
    "Use the cover actions, then scroll the activity sheet up to the header.",
    Shared,
    crate::adaptive_demo::story,
);
