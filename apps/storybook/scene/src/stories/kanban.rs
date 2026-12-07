use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    51,
    "Kanban",
    "Kanban",
    "Move task cards between columns, including an empty column.",
    Shared,
    crate::dnd_demo::kanban,
);
