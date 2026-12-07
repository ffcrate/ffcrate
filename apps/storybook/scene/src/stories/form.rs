use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    4,
    "Form",
    "Project draft",
    "Prepare a handoff note and select the title through a child handle.",
    Shared,
    crate::portable::form_story,
);
