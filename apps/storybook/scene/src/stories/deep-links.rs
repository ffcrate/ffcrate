use super::{Availability::Native, Story};

pub(super) const PAGE: Story = Story::new(
    17,
    "Deep links",
    "Deep links",
    "Return to the app from a browser using a custom URL.",
    Native,
    crate::portable::deep_links_story,
);
