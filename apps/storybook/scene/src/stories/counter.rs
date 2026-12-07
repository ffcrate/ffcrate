use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    15,
    "Counter",
    "Counter",
    "A stateful component with Rust actions and a memoized preview.",
    Shared,
    crate::portable::counter_story,
);
