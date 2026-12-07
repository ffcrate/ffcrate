use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    39,
    "Drag & drop",
    "Drag & drop",
    "Swap two task cards or move one through the queue.",
    Shared,
    crate::dnd_demo::story,
);
