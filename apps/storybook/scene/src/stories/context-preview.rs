use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    50,
    "Context preview",
    "Context preview",
    "Hold or right-click a card to see its preview and reactions.",
    Shared,
    crate::content_demo::context_menu,
);
