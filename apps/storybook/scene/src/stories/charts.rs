use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    32,
    "Charts",
    "Charts",
    "Explore activity, quality and analytical charts with interactive legends and data export.",
    Shared,
    crate::chart_demo::story,
);
