use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    31,
    "Date and time",
    "Date and time",
    "Pick a date, time or event start inline or in a dialog.",
    Shared,
    crate::date_picker_demo::story,
);
