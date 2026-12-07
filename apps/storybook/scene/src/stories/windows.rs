use super::{Availability::Native, Story};

pub(super) const PAGE: Story = Story::new(
    6,
    "Windows",
    "Windows",
    "Open a second window or toggle fullscreen.",
    Native,
    |_| crate::window_actions(),
);
