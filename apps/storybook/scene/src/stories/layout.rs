use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    2,
    "Layout",
    "Layout",
    "Switch View between flex and grid using props or compiled classes.",
    Shared,
    |_| crate::layout_examples(),
);
