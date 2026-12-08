# FFCrate documentation

The documentation builds to a static directory. Component pages run interactive FFCrate scenes on Rust/Wasm Canvas. Shared stories also open in the DOM-based Web Storybook. Search and filters run against a local index. The Rust API reference is generated from the current workspace.

## Build and preview

Install Rust with the WebAssembly target and Python 3.9 or newer. From the repository root, run:

```sh
./scripts/build-docs.sh
python3 apps/docs-site/serve.py
```

[Local documentation](http://127.0.0.1:4392/) · [Implementation candidates](http://127.0.0.1:4392/ecosystem/#implementation-candidates)

Set `FFCRATE_WEB_PROFILE=web-dev` for a debug Web Storybook. If your toolchain ships its linker separately, point `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_LINKER` to `rust-lld`. Serve the output directory from the HTTP root so that generated page and asset URLs resolve.

The **Documentation** button in standalone Storybook opens the local documentation on port 4392 by default. Set `FFCRATE_DOCS_URL` at build time to use a different documentation address. Storybook hosted under the documentation links to the site's home page.

## GitHub Pages

Publishing a GitHub Release from a tag that contains the release workflow builds documentation, Rustdoc and Web Storybook from that commit. Pages serves the latest stable release from `ffcrate/ffcrate.github.io` and keeps the agent exports for previous SDK versions under `/agents/`. [Release workflow](../../.github/workflows/publish-pages.yml)

Run the workflow manually on `main` to refresh documentation for the current stable release. The generated SDK version must match that release's tag.

Set the Pages repository to deploy from `main` at `/(root)`. Create a fine-grained GitHub token for `ffcrate/ffcrate.github.io` with `Contents` set to **Read and write**. Save it as the `FFCRATE_PAGES_TOKEN` Actions secret in `ffcrate/ffcrate`. [Pages settings](https://github.com/ffcrate/ffcrate.github.io/settings/pages) · [Actions secrets](https://github.com/ffcrate/ffcrate/settings/secrets/actions)

For a local release build, use fresh directories for the site and Rustdoc.

```sh
mkdir -p target
docs_release=$(mktemp -d target/docs-release.XXXXXX)
FFCRATE_DOCS_SITE_URL=https://ffcrate.github.io \
    FFCRATE_RUSTDOC_TARGET_DIR="$docs_release/rustdoc" \
    ./scripts/build-docs.sh "$docs_release/site"
```

Attach the downloadable builds and their checksums to the matching release in `ffcrate/ffcrate` and update [Downloads](../../docs/guides/downloads.md) for each published version.

## Write interface examples in JSX

Follow the [homepage counter](../../examples/counter.rs) for UI in guides, Storybook and API examples. Nest tags, optional views and lists directly in `view!`. Use literal utility classes for fixed styles and typed props for computed values. Make JSX the first code panel when an equivalent Rust builder example is available. The course pages extract live JSX and Rust logic from `examples/night-signal` and `examples/field-notes`.

Show the short hook and action forms in `#[component]` first. In the hook reference, also show a named call for every API that accepts a slot key, action key or inspector label, with the case where that name is useful.

## Languages

English is served at `/`. Russian, Simplified Chinese, German, Spanish, Arabic, and Hebrew use `/ru/`, `/zh-hans/`, `/de/`, `/es/`, `/ar/`, and `/he/`. The language picker opens the current page in the selected language. Localized guides, libraries, and components also publish matching Markdown and search entries. Rustdoc and versioned agent exports use English.

Pass `--message-report PATH` to `build.py` to list the messages used by the current build and the missing translations per language. The locale catalogs hold translations for page content. The interface tables hold shared navigation labels and terminology.

Translate the full sentence around inline code and links. Keep the `⟦0⟧` slots for those spans and reorder them to fit the sentence. Keep API spelling and guide anchors as written. When a step names a button in an English example, use the button's exact label. Check both the rendered page and its Markdown export after changing a translation.

## Markdown and catalog

[`/llms.txt`](http://127.0.0.1:4392/llms.txt) indexes the guides, libraries, components, Cargo packages and stories. Per-version exports include `agents/<sdk-version>/llms.txt` and `agents/<sdk-version>/catalog.json`. Set `FFCRATE_DOCS_SITE_URL` when deploying to publish absolute URLs. In a local build, the URLs resolve against the server that hosts the output.

Append `index.md` to a guide, library or component URL to get its Markdown and API examples. HTML pages link to the index with `rel="describedby"` and the Markdown alternative with `rel="alternate"`. [Button Markdown](http://127.0.0.1:4392/components/button/index.md)

## Content sources

- [content.py](content.py) defines the module and component catalog, guide entries and Storybook routes.
- [Markdown guides](../../docs/guides/) provide the long-form content. The heading and first paragraph appear in navigation and search. Guide bodies support headings, paragraphs, lists, tables and code fences.
- [guide_catalogue.py](guide_catalogue.py) defines the lesson order. The [Night Signal source](../../examples/night-signal/) runs in Cargo and the embedded Wasm preview. A marker such as `{{source src/lib.rs#filter}}` includes the checked Rust region in the lesson's HTML and Markdown.
- [navigation.py](navigation.py) groups links into the main sections. The static build checks internal links and anchors.
- [package_catalogue.py](package_catalogue.py) reads workspace members through `cargo metadata`. The API index and the versioned catalog link to the published Rustdoc targets.
- [module_docs.py](module_docs.py) defines library quickstarts, use cases, demos and Rust API groups. The build checks their Rustdoc links.
- [hook_reference.py](hook_reference.py) builds the hook reference from Rust examples. A new public `Scope::use_*` method needs a description and an example.
- [migration-steps.tsv](data/migration-steps.tsv) records API mappings, migration steps and checks. [Upstream examples](data/migration-upstream.md) use the same stable identifiers.
- An ecosystem can supply a long-form [migration walkthrough](data/migration-guides/react-native/guide.md) for HTML and public Markdown, plus [agent instructions](data/migration-guides/react-native/agent.md) for the versioned export and the workspace skill. The walkthrough can include a Cargo-checked Rust region with `{{example recipe:react-native-order-note}}`.
- Markdown files in the walkthrough's `examples/` folder publish case pages linked from the overview, search and the agent catalogue. The root `/llms.txt` links to the versioned migration instructions.
- [library_examples.py](library_examples.py) extracts the JSX and builder variants from [preview scenes](../../tools/preview/src/library_examples). The initial preview runs the JSX variant. The Canvas under the quickstart runs that quickstart.
- [component_docs.py](component_docs.py) curates use cases, methods, accessibility and related components. [component_examples.py](component_examples.py) builds the code examples from [Storybook scenes](../storybook/scene/src/components/examples.rs). The live story uses [the shared parameters](../storybook/scene/src/components/parameters.rs).
- [agent_docs.py](agent_docs.py) exports the Markdown and versioned catalog. The [CLI and MCP guide](agent-guide.md) supplies the agent development page.
- [coverage.py](coverage.py) links external capabilities to FFCrate packages and describes their scope. [sdk_catalogue.py](sdk_catalogue.py) uses these mappings to identify implementation candidates. [storage_catalogue.py](storage_catalogue.py) includes the MMKV comparison.
- [device_pages.py](device_pages.py) generates profile, theme and orientation controls. The [Canvas host](../../tools/preview/src/gallery.rs) applies the device geometry and runs the shared scene.
- [build.py](build.py) writes localized HTML, search data, preview labels and Markdown using [localization.py](localization.py) and [the language catalogs](locales/).

## Refresh external references

Download the upstream indexes into `target/docs-source-indexes` with these filenames. Follow GitHub pagination with a page size of 100 to collect the complete organization lists.

| File | Primary source |
| --- | --- |
| `expo-sdk.md` | [Expo SDK Markdown](https://docs.expo.dev/versions/latest.md) |
| `expo-packages.json` | [Expo packages](https://api.github.com/repos/expo/expo/contents/packages?ref=main) |
| `flutter-sdk.html` | [Flutter API](https://api.flutter.dev/) |
| `flutter-packages.json` | [Flutter package tree](https://api.github.com/repos/flutter/packages/git/trees/main?recursive=1) |
| `swm-products.html` | [Software Mansion products](https://swmansion.com/products/) |
| `swm-repos-1.json`, `swm-repos-2.json` | [Software Mansion repositories](https://api.github.com/orgs/software-mansion/repos?per_page=100) |
| `swm-labs.json`, `swm-labs-2.json` | [Software Mansion Labs repositories](https://api.github.com/orgs/software-mansion-labs/repos?per_page=100) |

```sh
PYTHONDONTWRITEBYTECODE=1 python3 apps/docs-site/refresh_references.py target/docs-source-indexes YYYY-MM-DD
```

Use the date you downloaded the snapshot. Expo includes the third-party libraries linked from its SDK reference. Flutter includes exported SDK libraries and packages from the official repository. Software Mansion includes published products and active original repositories. Each comparison entry describes the available capability and its platform coverage.

## Device previews

[Interactive preview](http://127.0.0.1:4392/preview/) · [iOS and Android sketch](http://127.0.0.1:4392/preview/sketch/)

Select a profile, theme, orientation or scene. You can interact with the app and save a PNG with the device frame. Embedded stories use `/playground/embed/<route>/` and expose Canvas, Controls, Docs, Checks and Agents. The Web profile renders the DOM. iOS, Android, macOS and Windows profiles load the Canvas host with the corresponding viewport and safe area. The embed adapts its height to the content and library previews preserve scene state until you select **Reset scene**.

To preview your own scene, build a `cdylib` for `wasm32-unknown-unknown` with `ffcrate` without its `desktop` feature and with the local `ffcrate-preview` package. `browser_preview!` takes the scene type and a function of type `fn(&str) -> (SceneType, Model, String)`. The returned string is the `View` route. Open the compiled `.wasm` using **Open a Wasm module**. To embed the host yourself, pass a Canvas and a textarea to `mount` and use `configure` and `dispose` as needed. [Browser adapter](../../tools/preview/browser.mjs)

Profile changes provide `preview:device`, `preview:width`, `preview:height` and `appearance` in the model. The logical dimensions exclude the device frame and safe area. `registerFont` registers a Canvas font. PNG export requires image URLs that the browser permits in Canvas exports. Native commands are available through `onCommand`.

The preview reproduces FFCrate layout and device geometry. Check system fonts, native services and platform behavior on the target operating system.

The homepage illustration is [hero.jpg](assets/hero.jpg). The module cards use HTML and CSS. The macros page displays code from an FFCrate example.
