# Develop and verify a change

Show the changed behavior in Storybook, test the scene and run the affected host.

## Reproduce the behavior in a story {#story}

Build the story with the component and callbacks the app uses. Use local fixtures for states such as an empty list or a failed request. If the behavior needs a platform API, add it to the native story and use the browser to check the shared layout. [Storybook](/libraries/storybook/)

## Choose the test that can catch the regression {#tests}

Use a Rust test for a rule with no UI. Use Testkit to mount a scene at a known viewport and send the relevant actions. For an OS keyboard, dialog or permission prompt, run that step on the target platform.

```sh
cargo test --locked --offline -p ffcrate-night-signal --test listening_flow
```

The Night Signal test checks that Back preserves the search query and that a delayed playback reply leaves the new track selected. [UI test lesson](/guides/ship/verify/)

## Inspect development builds {#debug}

Open DevTools to inspect a mounted node, its hook slots and recent actions. On hosts that support Fast Refresh, a compatible scene can reload in the running process. If state resets after reload, check the scene ABI and whether the node or slot keys changed. [DevTools](/libraries/devtools/) · [Fast Refresh](/libraries/fast-refresh/)

## Rebuild docs and release targets {#docs}

Update the example along with the API. Course snippets come from the Rust files they link to. Rebuild the site and try the preview, links and Copy button. Before release, build with the intended features and launch the actual executable. [Rust API](/api/) · [Release guide](/guides/delivery/)
