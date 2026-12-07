use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    33,
    "Notifications",
    "Notifications",
    "Try in-app toast banners and system notifications in the same Storybook.",
    Shared,
    crate::notifications_demo::story,
);
