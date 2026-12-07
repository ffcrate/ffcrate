use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    28,
    "Data loading",
    "Data loading",
    "Try a typed Suspense boundary and swap its data adapter.",
    Shared,
    crate::runtime_demo::story,
);
