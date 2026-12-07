use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    5,
    "Media",
    "Media",
    "Try image fit and compare the custom typeface.",
    Shared,
    |cx| crate::media(cx.model),
);
