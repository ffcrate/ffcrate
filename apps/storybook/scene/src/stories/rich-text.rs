use super::{Availability::Native, Story};

pub(super) const PAGE: Story = Story::new(
    7,
    "Rich text",
    "Rich text",
    "Style selected text, paste an image, or edit its crop and fit.",
    Native,
    |cx| crate::rich_demo::page(cx.model, cx.view),
);
