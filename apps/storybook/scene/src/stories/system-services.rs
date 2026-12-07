use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    34,
    "System services",
    "System services",
    "Try the host's device APIs, media, private storage and map projection.",
    Shared,
    crate::system_demo::story,
);
