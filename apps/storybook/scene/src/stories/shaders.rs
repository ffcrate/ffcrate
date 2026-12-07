use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    11,
    "Shaders",
    "Shaders",
    "Try interactive shader buttons and animated materials for native surfaces.",
    Shared,
    crate::demos::content::shader_demo::story,
);
