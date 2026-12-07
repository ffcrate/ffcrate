use super::{Availability::Native, Story};

pub(super) const PAGE: Story = Story::new(
    9,
    "Updates",
    "Updates",
    "Verify and stage a complete application package from multiple sources.",
    Native,
    |cx| crate::desktop_demo::updates(cx.model),
);
