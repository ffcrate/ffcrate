use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    53,
    "Files and transfers",
    "Files and transfers",
    "Receive a PDF and resume a verified download from its saved checkpoint.",
    Shared,
    crate::transfer_demo::story,
);
