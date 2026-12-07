use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    25,
    "Sticky sidebar",
    "Sticky sidebar",
    "Keep a long filter panel within reach while browsing a activity log.",
    Shared,
    crate::sticky_demo::story,
);
