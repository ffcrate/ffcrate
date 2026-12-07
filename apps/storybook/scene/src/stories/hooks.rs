use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    16,
    "Hooks",
    "Hooks",
    "Inspect typed context and the snapshot of an external store.",
    Shared,
    crate::portable::hooks_story,
);
