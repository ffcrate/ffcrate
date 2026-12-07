use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    54,
    "Speech",
    "Speech",
    "Install a local speech model, dictate a message and try system synthesis.",
    Shared,
    crate::speech_demo::story,
);
