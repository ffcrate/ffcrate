# Filter mixes by mood

Send the selected mood from a custom button to the scene and show only the matching mixes.

## Try the filter {#run}

```sh
cargo run --locked --offline -p ffcrate-night-signal -- actions
```

Choose `Focus` to see Relay at Dusk and Blue Hour. Choose `Unwind` to see Glass Tide. `All` brings back all three cards. Filtering leaves the featured mix in place.

## Give the buttons one action ID {#dispatch}

`<Pressable>` handles activation, hover and keyboard focus. The class list defines the chip's shape and ripple. The `selected` prop follows the current filter and the two colors come from the listening room's palette. Give the three chips the same action ID and a different `action_item` each. The scene receives an `ActionKind::ItemPress` with the selected item.

{{source src/artwork.rs#pressable}}

## Keep the count and the list in sync {#derived}

Store the selected mood in the window model. In the view, call `matching_tracks` with that mood. Use the result for both the cards and the count in the heading.

{{source src/lib.rs#filter}}

Try starting the window with `Unwind` selected. Set its initial model value, or change the default in `mood` and save an explicit value for `All`. On launch, the catalog should show one card. `All` should still show three.
