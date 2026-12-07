use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    27,
    "Animation",
    "Animation",
    "Try lifecycle and layout effects, animated values, and the drawing of an SVG outline.",
    Shared,
    crate::motion_demo::story,
);
