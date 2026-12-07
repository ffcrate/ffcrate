use super::{Availability::Native, Story};

pub(super) const PAGE: Story = Story::new(
    8,
    "Desktop",
    "Desktop",
    "Context menus, backdrop blur, custom windows and a menu bar extra.",
    Native,
    |cx| crate::desktop_demo::desktop(cx.model, cx.view.window),
);
