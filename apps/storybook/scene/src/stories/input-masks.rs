use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    36,
    "Input masks",
    "Input masks",
    "Format batch codes, dates and times while typing or pasting.",
    Shared,
    crate::date_picker_demo::masks,
);
