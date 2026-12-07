use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    37,
    "Phone input",
    "Phone input",
    "Enter a phone number with a country code and search regions.",
    Shared,
    crate::phone_demo::story,
);
