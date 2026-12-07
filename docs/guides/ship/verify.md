# Test search, navigation and playback

Run the scene with Testkit, then check sound and keyboard input in the running app.

## Run the behavior tests {#run}

```sh
cargo test --locked --offline -p ffcrate-night-signal --test listening_flow
```

The tests search by artist, save a mix and check that going back preserves the query. A phone-sized fixture checks that the player remains reachable. The playback test delivers an old status reply after switching tracks and verifies that the new track stays selected.

{{source tests/listening_flow.rs#round-trip}}

## Use the keyboard {#keyboard}

In the finished app, use Tab and Enter to reach `Search tracks`, filter the list, open a mix and save it. Choose `Back` and check that the query remains and the next tab stop is visible. From `Saved`, tab to the player buttons. [Testkit](/api/#ffcrate-testkit) · [WCAG keyboard guidance](https://www.w3.org/WAI/WCAG22/Understanding/keyboard.html)

## Listen on the target device {#audio}

Play Relay at Dusk in the desktop app or browser preview. Check that sound starts and elapsed time advances. Pause, confirm that sound stops, then switch to the next mix. This exercises the device's decoder and audio output as well as the scene. [DevTools](/libraries/devtools/)
