use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    20,
    "Controls",
    "Controls",
    "Compare touch targets, progress, icon sets and form controls.",
    Shared,
    crate::controls_demo::story,
);
