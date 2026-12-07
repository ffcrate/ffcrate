use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    0,
    "Overview",
    "Overview",
    "Explore the shared components and try their interactions.",
    Shared,
    |cx| crate::overview(cx.model, cx.view, cx.platform),
);
