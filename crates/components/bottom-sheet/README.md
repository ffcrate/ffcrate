# FFCrate Bottom Sheet

`ffcrate-bottom-sheet` provides a controlled lower panel for Canvas and DOM scenes. A modal sheet isolates focus and displays a backdrop. A persistent sheet leaves the surrounding scene interactive. Set snap positions in logical pixels or as fractions of the viewport.

```rust
use ffcrate::{Action, Edges, GlobalId, Model, Node, Size, View, view};
use ffcrate_bottom_sheet::{BottomSheet, Detent, State};

const ID: GlobalId = GlobalId::new(340);
const DETENTS: &[Detent] = &[Detent::Fraction(0.55), Detent::Fraction(0.92)];

fn sheet() -> BottomSheet<'static> {
    BottomSheet::new(ID, 350, "Report filters", DETENTS).sequential(true)
}

fn panel(model: &Model, view: &View, size: Size, safe_area: Edges) -> Option<Node> {
    let panel = sheet();
    panel.render(
        State::load(model, view.window, ID),
        size,
        safe_area,
        Some(view! { <Heading level={2} text="Report filters" /> }),
        [view! { <Field key={370} action={370} label="Note" value={model.get("report.note")} /> }],
        Some(panel.close_button("Done")),
    )
}

fn update_sheet(model: &mut Model, action: &Action, size: Size, safe_area: Edges) -> bool {
    let mut state = State::load(model, action.window, ID);
    if sheet().update(&mut state, action, size, safe_area).is_none() {
        return false;
    }
    state.store(model, action.window, ID);
    true
}
```

Bind the opener to `sheet().open_action()`, include `panel` in the scene, and call `update_sheet` from `Scene::update`. Store the `Change` for action `370` in `report.note`. Pass the current root dimensions and safe-area insets in logical points. Reserve the four consecutive actions starting at the sheet's action ID. Use `State::snap_to` or `State::dismiss` for direct control. `Change::Dismissed` provides the dismissal reason.

Drag the handle to change positions. The header and footer stay in place as the body scrolls. Tapping the handle changes the snap point with a keyboard-accessible action. `dismiss_on_backdrop`, `dismiss_on_escape`, and `dismiss_on_drag` control each dismissal path. `max_width` limits wide layouts and `animation_ms` sets the snap animation duration.

The host fits the panel above the software keyboard using the current visible area. The chosen detent is retained and the sheet returns to it when the keyboard closes. The [Storybook example](../../../apps/storybook/scene/src/components/sheet.rs) includes both a text field and a pinned footer.
