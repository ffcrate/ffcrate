use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    13,
    "Navigation",
    "Orders",
    "Open an order and return to the draft you left in the list.",
    Shared,
    crate::portable::orders,
);
