## Develop with the local FFCrate agent

The CLI uses Python 3.9 or later and the standard library. The native app bridge is available in debug builds with the Cargo feature `agent` enabled. The MCP server uses stdio. The app bridge listens on loopback and accepts the session token created when the CLI starts the application. A release build has no agent bridge.

### Start a project with Storybook

```sh
python3 tools/agent/ffcrate-agent new inventory-app
cd inventory-app
cargo run --locked --offline
cargo run --locked --offline --bin storybook
cargo test --locked --offline
```

The generated project builds the app and Storybook as separate executables. Both share the same JSX screens and Rust state. Follow the generated counter for the short hook forms in `#[component]`. Nest children in `view!` and keep fixed styles in literal classes. Pass `--no-storybook` when the app owner has chosen to skip Storybook. An existing project can remove `storybook` from its default Cargo features to disable the default Storybook build.

### Launch a debug target

```sh
cargo build --locked --offline -p ffcrate-gallery --features agent
python3 tools/agent/ffcrate-agent launch macos

FFCRATE_MOBILE_AGENT=1 sh scripts/build-mobile-storybook.sh ios
python3 tools/agent/ffcrate-agent launch ios --device DEVICE --artifact 'target/mobile/ios/debug/FFCrate Storybook.app'

FFCRATE_MOBILE_AGENT=1 sh scripts/build-mobile-storybook.sh android
python3 tools/agent/ffcrate-agent launch android --device emulator-5554 --artifact target/mobile/android/debug/ffcrate-storybook.apk
```

Use `launch windows` for an executable built on Windows with the same feature. In your own native app, call `Application::agent_from_launcher()` behind `#[cfg(all(debug_assertions, feature = "agent"))]` and set your app's `agent` feature to `ffcrate/agent`. Mobile launch accepts `--app-id` and a fully qualified Android `--activity`. Android launch needs a debuggable APK so `adb run-as` can hand the token to the app.

For web, use `FFCRATE_WEB_PROFILE=web-dev FFCRATE_WEB_AGENT=1 sh scripts/build-web-storybook.sh`. Open the locally served Storybook in a separate Chromium profile with a loopback DevTools port, then run `launch web --device PORT --artifact URL`. The adapter uses Node.js 22 or later. Native targets use the FFCrate semantic tree and host input pipeline. The web adapter uses Chromium's DOM and input protocol.

### Connect and inspect

```sh
python3 tools/agent/ffcrate-agent --session SESSION config codex
python3 tools/agent/ffcrate-agent --session SESSION inspect --details
python3 tools/agent/ffcrate-agent --session SESSION test chat-composer
```

Use `config claude`, `config cursor` or `config vscode` for JSON configuration. `tools` prints the input schemas for CLI and MCP. `sessions` lists saved sessions. The server negotiates MCP 2026-07-28 and the supported legacy handshake revisions.

Use semantic selectors with `role`, `name` or an opaque string `id`. Native frames use logical window coordinates. Web inspection includes elements below the viewport with `presented: false`. A web tap scrolls to the target and checks which element would receive the pointer. Inspection returns controls, focus, measured keyboard inset, component identities, typed hook previews, render changes, thread callback rates and source locations. `ffcrate_edit_hook` applies a typed edit through the DevTools hook codec. `ffcrate_reload` reports whether a staged native scene module was applied. The web command reloads the document.

The native inspector and the web inspector can copy a selected component's context, including its source, hook values, current route and recent commits. For automation, use `ffcrate_element_context`. `ffcrate_preview` opens a story from the installed catalogue and returns an image and the rendered tree after the story heading appears.

Choose **Inspect** in the debug web Canvas toolbar or **Dev menu → Open DevTools** in the application. Select a keyed view or component to try a background, text color, radius, padding, gap, font size or opacity. Apply in the Appearance section and use Reset appearance to restore the values from the scene. The override belongs to the current debug window and route, and the inspector applies it before the renderer measures the tree.

### Capture repeatable evidence

`ffcrate_test` reads a scenario from the workspace. The Chat composer example opens the story, checks focus and frames around the real software keyboard, types several lines, sends the draft, and captures screenshots and a Chrome Trace file. The report records failures and artifacts per step under `target/ffcrate-agent/artifacts/`. `counter` is a shorter scenario for native or web. The initial Chat composer scenario assumes a fresh process. Rerunning against a session with an existing identical message can produce an ambiguous selector.

Use `ffcrate_evaluate` on multiple scenario reports to group failures and median elapsed times by platform and story. Pass `baseline` reports to compare runs with different agent instructions or tools. Keep the scenario, target and starting state the same across runs. Use `ffcrate_trace_summary` for phase-level median, p95 and maximum durations, callback cadence, memory, and view counters. Reports preserve partial evidence when a scenario fails.

Use `ffcrate_accessibility` to find missing accessible names, duplicate semantic identifiers and invalid focus. Small hit areas are marked for manual review. Check screen-reader reading order and interaction on the target OS when accepting a change.

### Author, build and diagnose

- `ffcrate_catalog` searches stories, API components, libraries and guides. `ffcrate_docs` reads Markdown and `ffcrate_tokens` shows the theme values the SDK uses. Run `scripts/build-docs.sh` and retain the generated `agents/<version>/` directory for each published SDK. Use `--project PATH` to detect the application's SDK or `--version VERSION --docs PATH` to pin an archived catalogue.
- `ffcrate_scaffold` prints a JSX screen, story or form. `ffcrate_map_design` reads local Figma document and variable data plus explicit mappings. It returns a JSX view and IDs requiring manual mapping.
- `ffcrate_check` returns compiler diagnostics and a local log. `ffcrate_migrations` extracts deprecations from the actual SDK. `ffcrate_release_dependencies` checks the locked normal and build graph.
- `ffcrate_build_artifact` reports size and SHA-256 for a build or signed update artifact. `ffcrate_verify` combines package tests, dependency checks, artifact hashes and scenario evidence. Both CLI and MCP report failures in machine-readable form.
- `ffcrate_crash_report` accepts Apple `.ips` reports, Android native tombstones and Play Vitals `reportText`, Sentry event JSON, and FFCrate's local frame export. Symbolication uses the build ID and a verified local symbol file. Java/Swift operations without native frame addresses and vendor backend APIs remain outside this command.
- `ffcrate_skills` discovers workspace recipes or reads a package's explicitly declared `[package.metadata.ffcrate]` `skills` entries.

### Hook keys in generated code

Use the short forms in examples for readers. When editing app code, preserve any existing explicit key. Use the named `cx` methods in helpers without `#[component]` and where a key is part of the component's contract. Derive keys for repeated calls in one scope from stable item IDs.

| API | When to use an explicit name |
| --- | --- |
| `use_state` | Preserve a state slot when renaming a binding. The window, component instance, key and value schema determine which saved value is read. |
| `use_memo`, `use_ref`, `use_imperative_ref` | Give repeated calls in one scope distinct cache or reference slots. |
| `use_element_ref` | Keep a target key stable when callers address the same element, or assign a distinct key to each target in a loop. |
| `use_effect`, `use_imperative_handle` | Give each effect or handle publication in a reusable helper its own lifecycle slot. Setup and cleanup match by that slot. The short statements have separate slots per call site. |
| `use_sync_external_store` | Choose one slot per subscription when a helper runs several times in one scope. Pass store identity separately to control when to resubscribe. |
| `on`, `on_press` | Preserve an existing action ID or use the same key intentionally for a control's different event kinds. Render and dispatch must calculate the same ID. |
| `use_worklet` | Preserve a lane ID or choose a recognizable thread name for diagnostics. Keep the host program ID as a separate argument. |
| `use_debug_value` | Give diagnostics distinct inspector labels. The label is display text. |

`use_derived`, `use_context`, `use_service`, `use_safe_area`, `use_dimensions`, `use_orientation` and `use_viewport` have no slot-name parameter. `on_worklet` takes the existing worklet handle. See short and named examples in the [hook reference](/libraries/hooks/#api).

### Local design and release inputs

Pass the Figma component key or instance ID as the key in `components`. A mapped control needs an action ID. Use `tokens` to map a variable ID, name or key to a FFCrate role. The CLI reports constraints it cannot infer. A minimal mapping looks like this.

```json
{
  "components": {"figma-send-button-key": {"type": "Button", "action": 101, "label": "Send"}},
  "tokens": {"VariableID:31:5": "accent"}
}
```

Archive symbol files alongside the release and record the per-file SHA-256 using `ffcrate_build_artifact`. The archive JSON has `schema: 1` and a `builds` object keyed by crash-report build ID. Each entry supplies `path`, `sha256` and `format` (`macho`, `elf`, `pe`). Mach-O entries can also set `arch`. Point `path` at the dSYM's DWARF file, an unstripped ELF, or the PE image with its corresponding debug data. Mach-O uses `xcrun atos`. ELF and PE use an installed `llvm-symbolizer`. Rows without a matching build stay unresolved.

```sh
python3 tools/agent/ffcrate-agent call ffcrate_verify --args '{"package":"ffcrate","replays":["target/ffcrate-agent/artifacts/SESSION/runs/RUN/report.json"],"artifacts":["target/release/app"],"output":"ci"}'
```

### References

Next.js provides the version-matched documentation reference, and Storybook provides the component catalogue and interaction reference. [Next.js AI tooling](https://nextjs.org/docs/app/guides/ai-agents), [Storybook MCP](https://storybook.js.org/docs/ai/reference/mcp-server).

Slint and Flutter show how to separate a fast test backend from UI integration tests. The FFCrate scenario exercises the running app with its system keyboard. [Slint testing backend](https://github.com/slint-ui/slint/blob/master/internal/backends/testing/README.md), [Flutter WidgetTester](https://api.flutter.dev/flutter/flutter_test/WidgetTester-class.html), [Dart MCP](https://dart.googlesource.com/ai/+/HEAD/pkgs/dart_mcp_server/README.md).

The input and crash adapters follow the published data contracts. [Figma node types](https://developers.figma.com/docs/rest-api/file-node-types/), [Apple symbolication](https://developer.apple.com/documentation/xcode/adding-identifiable-symbol-names-to-a-crash-report), [Sentry debug files](https://docs.sentry.io/platforms/native/data-management/debug-files/).

Discovery and tool calls use the versioned MCP contracts. [MCP discovery](https://modelcontextprotocol.io/specification/2026-07-28/server/discover), [MCP versioning](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning).
