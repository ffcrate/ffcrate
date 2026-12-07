use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    55,
    "Graphics surfaces",
    "Graphics surfaces",
    "Glass, a color mesh, and a live GPU surface.",
    Shared,
    crate::demos::content::graphics_demo::story,
);
