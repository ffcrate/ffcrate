use super::{Availability::Browser, Story};

pub(super) const PAGE: Story = Story::new(
    19,
    "Connect",
    "Browser handoff",
    "Return to the native Storybook with a demo callback.",
    Browser,
    |_| crate::portable::connect_story(),
)
.detail(&["/connect/"]);
