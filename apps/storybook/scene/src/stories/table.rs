use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    23,
    "Activity table",
    "Activity table",
    "Explore a virtualized activity table with an inclusive date filter.",
    Shared,
    crate::table_demo::story,
);
