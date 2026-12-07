use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    30,
    "Media panel",
    "Media panel",
    "Dock a player, expand it above the app, or open a conference. Rotate the simulated display to test fullscreen.",
    Shared,
    crate::media_panel_demo::story,
);
