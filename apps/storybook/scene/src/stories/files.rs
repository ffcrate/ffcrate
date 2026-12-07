use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    35,
    "File drop",
    "File drop and previews",
    "Choose or drop local documents and photos.",
    Shared,
    crate::widgets_demo::files,
);
