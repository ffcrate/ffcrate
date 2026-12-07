use ffcrate::Node;

use crate::catalog::{Availability, Story};

pub(super) const PAGE: Story = Story::new(
    26,
    "File layouts",
    "Nested file layouts",
    "Scroll both logs and switch between Summary and Details.",
    Availability::Shared,
    |_| vec![Node::label().text("Report details · Project Atlas")],
)
.detail(&[]);
