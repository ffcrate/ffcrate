use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    1,
    "Gestures",
    "Gestures",
    "Try taps, a constrained pan and simultaneous two-finger transforms.",
    Shared,
    |cx| crate::gestures(cx.model),
);
