use super::{Availability::Native, Story};

pub(super) const PAGE: Story = Story::new(
    14,
    "Markdown",
    "Markdown",
    "Import Markdown into a rich document and export the edited document.",
    Native,
    |cx| crate::markdown_demo::page(cx.model, cx.view),
);
