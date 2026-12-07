use ffcrate::Node;

use crate::catalog::{Availability, Story};

pub(super) const PAGE: Story = Story::new(
    26,
    "File layouts",
    "Nested file layouts",
    "Enter a draft, scroll the workspace log, and open Reports.",
    Availability::Shared,
    |_| vec![Node::label().text("Workspace overview")],
);
