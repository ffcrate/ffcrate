use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    18,
    "Order details",
    "Orders",
    "Open an order and return to the draft you left in the list.",
    Shared,
    crate::portable::order_detail,
)
.detail(&["/navigation/1042/", "/navigation/details/"]);
