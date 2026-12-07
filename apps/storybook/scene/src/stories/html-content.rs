use super::{Availability::Shared, Story};

pub(super) const PAGE: Story = Story::new(
    49,
    "HTML and WebView",
    "HTML and WebView",
    "Read a native HTML document and open an embedded page.",
    Shared,
    crate::content_demo::html,
);
