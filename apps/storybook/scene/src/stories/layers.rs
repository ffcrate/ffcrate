use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    22,
    "Layers",
    "Layers and portals",
    "Open a window layer or move a mounted editor between parents.",
    Shared,
    crate::layers_demo::story,
);
