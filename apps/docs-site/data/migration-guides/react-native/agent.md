# Port the user's React Native app to FFCrate

Use this guide when the owner of a React Native or Expo app asks you to migrate it. Start in the repository they share with you. The public FFCrate documentation and its Markdown examples are enough to plan the port. Use the installed SDK source when it is available.

## Inspect the app and choose a first route

1. Read the app's project instructions, package manifests and lockfile. Identify the actual app entry point, target OSes, native modules, permissions, linking, storage and release identity. For Expo inspect app config and config plugins.
2. Resolve the FFCrate SDK version from the destination Cargo manifest or the SDK version selected by the user. Use the docs and Rust API for that version. Start with one route or user workflow and its direct dependencies.
3. Capture the route contract before editing. Include its URL and Back behavior, inputs, success and error states, data that survives restart, and affected system actions. Save the original scenario or a fixture for comparison.

## Pick replacements using the public examples

- [Draft form](/migrate/react-native/draft-form/index.md) maps controlled TextInput, button actions, focus and saved state.
- [Virtual support queue](/migrate/react-native/feed-list/index.md) uses FlashList and stable record IDs through sorting and scrolling.
- [Order link](/migrate/react-native/order-deep-link/index.md) validates and routes the existing URL on launch and while the app runs.
- [Swipe to archive](/migrate/react-native/swipe-to-archive/index.md) maps gesture thresholds, completion and cancellation, with an accessible button.
- [Import drafts](/migrate/react-native/transfer-drafts/index.md) exports app data through its source API and imports it with a retry-safe native transaction.

For the official tutorial ports, start with [controlled text input](/migrate/react-native/pizza-translator/index.md), [sectioned lists](/migrate/react-native/contact-sections/index.md) or [a JSON-backed screen](/migrate/react-native/fetch-movies/index.md). For Expo, use [photo selection and preview](/migrate/expo/pick-photo/index.md). The [Tailwind compatibility map](/migrate/react-native/tailwind-classes/index.md) lists which NativeWind tokens can carry over, how their values differ and which props replace missing utilities.

Use the package links in the [React Native migration guide](/migrate/react-native/index.md) and the [FFCrate API index](/api/) to confirm types, Cargo features and host support for the actual imports. For each required behavior, record direct support, partial support, an adapter, or a gap. Retain the existing service when a required capability needs an adapter.

## Keep paired examples equivalent

Compare the same boundary on both sides. Show data preparation, callbacks and native adapters on both sides if they are part of the comparison. For a single widget, pass the same input to both snippets. Use the literal class map for fixed styles. A JSX control infers its key from its action unless the app supplies a different key. Use one `on([kind1, kind2], ...)` for a control with multiple outcomes. Place mapped iterators and conditional children directly inside `view!`, and use `gesture_config!` when only a few gesture defaults change.

In a component with short hooks or `<Suspense>`, let `#[component]` add the scope. Write labels as `<Text>Loading...</Text>` or `<Text>{label}</Text>`.

For a Suspense screen, use `<Suspense fallback={…}>` in `view!` and put `resource.read()?` inside its child. Give each request its own resource and render errors from its resolved result. See the [movie list port](/migrate/react-native/fetch-movies/index.md).

## Implement and confirm one route

1. Write the target tree in Rust with [FFCrate styling and view syntax](/guides/styling/index.md). Nest tags in `view!` and insert computed nodes or lists with `{child}` and `{rows}`. Use literal classes for fixed styles and typed props for values from state or measurements. Keep interactive keys stable and derive row keys from record IDs. Put persistence and OS calls in the owning service or host.
2. Keep the route contract and data format compatible during the pilot. For a replacement release, preserve the store identity, compatible signing and access to saved data. Test imports on a copy and verify that a retry creates no duplicates or overwritten edits.
3. When the FFCrate checkout and CLI are available, use the [migration tool](/migrate/tool/index.md) to inventory dependencies and optionally generate a pilot in a new directory. Its `manual` output records the work that still needs a port.
4. Run Cargo checks with the application's feature set. [Use FFCrate Testkit](/guides/ship/verify/index.md) for scene behavior, then run the same scenario on each requested host. Exercise the keyboard, back navigation, cold and warm links, accessibility and system failures that affect the route. For an app update, verify a signed install over the existing build.

Report the source and target versions, the migrated route, API mappings, the commands and artifacts, what ran on each host and any remaining blockers. Keep build results and runtime evidence distinct.
