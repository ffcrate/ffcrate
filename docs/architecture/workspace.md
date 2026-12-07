# FFCrate workspace

The FFCrate checkout is the Git and Cargo root for the SDK, all Storybook targets, the documentation site and the build tools. Its root `Cargo.toml` defines `ffcrate`, the workspace members and the first-party dependency paths. `Cargo.lock` resolves the full workspace. Cargo builds `ffcrate` and the desktop Storybook when invoked at the root without a package selection.

## Packages and applications

| Path | Responsibility |
| --- | --- |
| [`crates/ffcrate/`](../../crates/ffcrate) | SDK sources, native bridge code and build script. The SDK package manifest lives at the root. |
| [`crates/macros/`](../../crates/macros) | JSX-style `view!`, `classes!`, `#[component]` and `file_routes!`. |
| [`crates/foundation/`](../../crates/foundation) | Drag and drop, locale and translations, masks, civil date and time, shader materials. |
| [`crates/components/`](../../crates/components) | Charts, HTML rendering, pickers and tables. Component packages can use the public `ffcrate` API. |
| [`crates/data/`](../../crates/data) | Assets, cache, HTTP and mapped storage. |
| [`crates/platform/`](../../crates/platform) | Window and device metrics, notifications, media library, authentication, secrets, WebView and Android service bindings. |
| [`db/`](../../db), [`files/`](../../files), [`phone/`](../../phone) | Canonical `ffcrate-db`, `ffcrate-files` and `ffcrate-phone` packages at their established path-dependency locations. |
| [`apps/storybook/`](../../apps/storybook) | The shared Storybook scene, desktop and mobile hosts, web app and debug scene package. |
| [`apps/docs-site/`](../../apps/docs-site) | Static site generator, translated content, examples and reference catalogue. |
| [`tools/`](../../tools) | Icon font compiler, desktop packer and installer, Canvas preview, testkit and local agent CLI/MCP. |
| [`assets/`](../../assets), [`examples/`](../../examples), [`tests/`](../../tests) | Shared brand and test assets, runnable SDK examples and integration tests. |
| [`scripts/`](../../scripts) | Development and distribution entry points run from the root. |

Cargo package names are independent of their directories. Use `cargo ... -p ffcrate-table`, for example. Applications with `ffcrate = { path = "../ffcrate" }` and consumers of `db/`, `files/` and `phone/` can keep those paths. Workspace dependencies use `{ workspace = true }`. Each consumer selects the features it needs in its own manifest. Release builds use first-party crates, first-party browser code and the relevant OS or browser APIs.

## SDK source boundaries

The [crate root](../../crates/ffcrate/src/lib.rs) exposes `Node`, `Scene`, `Model`, hooks and component APIs. It also exposes the existing `ffcrate::desktop`, `ffcrate::mobile` and `ffcrate::web` namespaces. Use the public exports when building an app or another package.

| Path under `crates/ffcrate/src/` | Responsibility |
| --- | --- |
| `tree/` and `style/` | Node data, builders, component properties, styling, tokens, theme and appearance. |
| `runtime/` | Scene and actions, state and hooks, service scopes, typed suspension, viewport and safe-area integration. |
| `navigation/` | Stack navigation, file-based routing and deep-link parsing. |
| `input.rs`, `layout.rs`, `layout/`, `animation.rs`, `animation/` | Events and gesture recognition, shared measurement and flex/grid algorithms, motion and timeline behavior. |
| `text/` and `widgets/` | Rich documents, editing types and Markdown, built-in UI components and their state. |
| `render/canvas/` | Draw and measure contract, retained UI, layout cache, paint, pointer and keyboard routing, scrolling, editors and overlay placement. |
| `render/dom/` | Projection to semantic HTML, style generation, keyed patches, hydration, browser events and DOM session. |
| `render/paint/` | Drawing primitives, vector paths and gradient painting. |
| `host/native/` | Window session, native event dispatch, canvas bridges, OS interfaces, jobs, worklets and services. |
| `development/` and `distribution/` | DevTools and Fast Refresh, and signed OTA release selection and staging. |

The Canvas renderer and native host share the layout and input engine with embedded callers. The DOM renderer projects the tree to elements and styles and delegates DOM layout to the browser. Native code lives in [`crates/ffcrate/native/`](../../crates/ffcrate/native), with AppKit and UIKit sources in `apple/`, C and Java bridge code in `android/`, and bridge contracts in `include/`. The [SDK build script](../../crates/ffcrate/build.rs) selects sources and system frameworks for the target. Application manifests and entitlements live beside the mobile Storybook.

Keep reusable component builders and state together under `widgets/`. Put platform-neutral state in the relevant widget or runtime module and route host effects through `Scene`, `Action` and `WindowCommand`. Put rendering and interaction details in the renderer that owns them. Use a separate crate when there is a separately consumable library, binary, feature or platform boundary. The SDK, optional component packages, app examples and tools have distinct Cargo targets.

## Storybook source and resources

- `scene/src/catalog.rs` and `scene/src/stories/` define routes and platform availability. Add portable stories here once for desktop, mobile and web.
- `scene/src/demos/` contains example views and their feature-specific state and handlers. `scene/src/shell/` owns application chrome, navigation and appearance.
- `desktop/`, `mobile/` and `web/` own startup and system integration. The debug `dev-scene/` package loads the same scene. Keep platform-specific examples scoped to their catalog availability.
- `apps/storybook/assets/` holds demo fonts, images and icon source. `assets/brand/` holds the shared SVG and system icons. `assets/test/ota/` holds test keys and signed fixtures consumed by Storybook and the packaging tests.
- Generated bundles, Wasm and site output belong under `target/`. The static site build joins DOM Storybook, Canvas preview and Rustdoc. See the [documentation site guide](../../apps/docs-site/README.md) for editing pages and examples.

## Desktop setup

`tools/pack/src/bin/setup.rs` connects the FFCrate setup scene to the installation worklet. `setup/jobs.rs` handles package preparation and installation. `setup/progress.rs` models reported progress, and `setup/webview2.rs` handles Evergreen deployment. The Windows setup and uninstaller share the filesystem and registry operations in `tools/pack/src/windows_install/` and use the same receipt format.

## Build and verification

Run these commands from the FFCrate root.

| Target | Command |
| --- | --- |
| Workspace tests | `cargo test --locked --offline --workspace --all-features` |
| Embedded core with `no_std + alloc` | `cargo check --locked --offline -p ffcrate --no-default-features` |
| Static desktop release | `cargo build --locked --offline --release --no-default-features -p ffcrate-gallery` |
| macOS app bundle | `./scripts/open-storybook-macos.sh --release` |
| iOS Simulator and Android emulator | `./scripts/build-mobile-storybook.sh ios` and `./scripts/build-mobile-storybook.sh android` |
| Web Storybook with SSR and PWA export | `./scripts/build-web-storybook.sh` |
| Documentation site | `./scripts/build-docs.sh` |
| Agent tool contracts | `python3 -B -m unittest discover -s tools/agent/tests` |
| Desktop packaging | `cargo run --locked --offline -p ffcrate-pack --bin ffcrate-pack -- --help` |

For runtime checks, use the [desktop and web Storybook instructions](../../README.md#run-storybook) and [mobile simulator instructions](mobile.md#build-and-run). Run `cargo tree --locked --offline -p ffcrate-gallery --no-default-features -e normal,build` to inspect the desktop release dependency graph. Cross-target `cargo check` validates the Rust and build-script branches for that target. Use the target OS to exercise windows, input and native services.
