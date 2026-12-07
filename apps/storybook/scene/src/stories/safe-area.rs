use ffcrate::{ColorRole, Insets, Node, hooks::Scope};

use super::{Availability::Shared, Story, StoryView};

pub(super) const PAGE: Story = Story::new(
    24,
    "Safe area",
    "Safe area",
    "Compare the window's system insets with the insets still needed at the content root.",
    Shared,
    render,
);

fn render(cx: &StoryView<'_>) -> Vec<Node> {
    vec![Scope::render(cx.model, cx.view, 78_601, |scope| {
        let safe_area = scope.use_safe_area();
        let viewport = scope.use_viewport();
        let mut panel = Node::column()
            .gap(8.0)
            .padding(14.0)
            .radius(10.0)
            .background_role(ColorRole::Surface);
        if let Some(area) = safe_area {
            panel = panel
                .child(crate::title("Content root", 17.0))
                .child(crate::caption(sides(area.insets())))
                .child(crate::title("System insets", 17.0))
                .child(crate::caption(sides(area.system_insets())));
            if let Some(snapshot) = viewport {
                let visible = snapshot.dimensions.visible();
                panel = panel.child(crate::caption(format!(
                    "Snapshot {} · {} · visible {:.0} × {:.0} pt",
                    snapshot.revision,
                    if snapshot.safe_area() == area {
                        "same insets"
                    } else {
                        "different insets"
                    },
                    visible.width(),
                    visible.height(),
                )));
            }
        } else {
            panel = panel.child(crate::caption("Waiting for the first window measurement."));
        }
        panel
    })]
}

fn sides(insets: Insets) -> String {
    format!(
        "Top {:.0} · Right {:.0} · Bottom {:.0} · Left {:.0} pt",
        insets.top(),
        insets.right(),
        insets.bottom(),
        insets.left()
    )
}
