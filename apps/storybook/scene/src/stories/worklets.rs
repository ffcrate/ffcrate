use super::{Availability::Native, Story};

pub(super) const PAGE: Story = Story::new(
    21,
    "Worklets",
    "Worklets",
    "Create, schedule and stop a background thread.",
    Native,
    |cx| crate::worklet_demo::page(cx.model, cx.view),
);
