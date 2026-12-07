use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    38,
    "Chat composer",
    "Chat composer",
    "Scroll the conversation, then open the keyboard or grow the message field.",
    Shared,
    crate::portable::composer_story,
);
