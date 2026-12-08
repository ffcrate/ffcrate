# Downloads

Download a ready-to-run Storybook build or add the FFCrate SDK to a Rust project.

## Rust SDK {#rust}

```sh
cargo add ffcrate@0.9.0
```

Cargo builds the SDK libraries and their selected features for your target. The [package catalogue](/api/) lists the modules and their Rust API. [Packages on crates.io](https://crates.io/crates/ffcrate)

## Storybook 0.9.0 {#storybook}

| Target | Download | Run |
| --- | --- | --- |
| Web | [Web Storybook ZIP](https://github.com/ffcrate/ffcrate/releases/download/v0.9.0/ffcrate-storybook-web.zip) | Serve the extracted folder at the root of a local HTTP server. You can also [open Storybook online](/playground/). |
| macOS · Apple Silicon | [Application ZIP](https://github.com/ffcrate/ffcrate/releases/download/v0.9.0/ffcrate-storybook-macos-arm64.zip) | Extract and open the ad-hoc-signed `.app` bundle. |
| Windows · x64 | [Portable ZIP](https://github.com/ffcrate/ffcrate/releases/download/v0.9.0/ffcrate-storybook-windows-x64.zip) | Extract and run `ffcrate-gallery.exe` next to its `assets` folder. |
| Android · arm64 | [Storybook APK](https://github.com/ffcrate/ffcrate/releases/download/v0.9.0/ffcrate-storybook-android-arm64.apk) | Install the test-signed APK on an arm64 device with Android 8 or later. |
| iOS Simulator · Apple Silicon | [Simulator application ZIP](https://github.com/ffcrate/ffcrate/releases/download/v0.9.0/ffcrate-storybook-ios-simulator-arm64.zip) | Extract and drag the `.app` onto a running simulator. |

## WebAssembly modules {#wasm}

- [Web Storybook Wasm](https://github.com/ffcrate/ffcrate/releases/download/v0.9.0/ffcrate-web-storybook.wasm) pairs with the browser runtime and assets in the Web Storybook ZIP.
- [Device Preview Wasm](https://github.com/ffcrate/ffcrate/releases/download/v0.9.0/ffcrate-device-preview.wasm) runs with the Canvas adapter used by [Device Preview](/preview/).

[SHA-256 checksums](https://github.com/ffcrate/ffcrate/releases/download/v0.9.0/SHA256SUMS.txt) · [GitHub release](https://github.com/ffcrate/ffcrate/releases/tag/v0.9.0)
