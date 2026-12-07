use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    56,
    "Live transcription",
    "Live transcription",
    "Record a voice message and see the words as you speak.",
    Shared,
    crate::live_transcription_demo::story,
);
