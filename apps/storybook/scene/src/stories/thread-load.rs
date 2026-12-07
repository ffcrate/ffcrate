use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    18,
    "Thread load",
    "Thread load",
    "Run two CPU-bound threads alongside the UI and watch their progress and callback rates.",
    Shared,
    crate::thread_load::page,
);
