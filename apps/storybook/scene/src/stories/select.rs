use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    24,
    "Select",
    "Select",
    "Choose an access level or search and select several projects.",
    Shared,
    crate::select_demo::story,
);
