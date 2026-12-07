use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    3,
    "Lists",
    "Lists",
    "Try fixed-height rows, content padding and horizontal scroll fades.",
    Shared,
    |cx| crate::lists(cx.model, cx.platform),
);
