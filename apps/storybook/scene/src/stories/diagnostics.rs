use super::{Availability::Debug, Story, StoryView};

pub(super) const PAGE: Story = Story::new(
    19,
    "Diagnostics",
    "Diagnostics",
    "Inspect performance, runtime failures and warnings from the view tree.",
    Debug,
    render,
);

fn render(_cx: &StoryView<'_>) -> Vec<ffcrate::Node> {
    #[cfg(debug_assertions)]
    return crate::diagnostics_demo::page(_cx);
    #[cfg(not(debug_assertions))]
    Vec::new()
}
