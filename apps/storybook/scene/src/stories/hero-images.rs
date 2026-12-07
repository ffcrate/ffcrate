use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    52,
    "Hero images",
    "Hero images",
    "Open a cropped thumbnail and watch the same image travel into the viewer.",
    Shared,
    crate::hero_demo::story,
);
