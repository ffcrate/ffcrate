# Web and static export

Render HTML on the server or at build time, then add a browser session if the page needs to respond to input.

## Choose HTML, DOM or Canvas {#rendering}

| Goal | API or host | What the reader gets |
| --- | --- | --- |
| Server HTML or static export | `Dom::new` and `Dom::html` | HTML with the first view already rendered |
| Interactive web app | `Session`, Wasm and the browser adapter | DOM updates, input and browser navigation |
| Device and component preview | `ffcrate-preview` and its Canvas adapter | A live scene in a chosen viewport and safe area |

The Night Signal export writes the initial view and covers to disk. The Web Storybook also attaches a Wasm session and can start with an empty root in SPA mode. [Export the first screen to HTML](/guides/ship/web-host/)

## Run the Web Storybook {#storybook}

Run these commands in a POSIX shell from the SDK repository. They build and serve the default release export. [Rust WebAssembly target](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html)

```sh
rustup target add wasm32-unknown-unknown
./scripts/build-web-storybook.sh
./target/release/ffcrate-web-storybook serve target/storybook-web 127.0.0.1:4387
```

Open the Navigation story, type a draft, open its detail page and use the browser's Back button. The draft should still be there. Load the SPA entry to see the same app start from a client render. With a custom build profile, substitute its executable and output paths. [Navigation story](http://127.0.0.1:4387/navigation/) · [SPA entry](http://127.0.0.1:4387/?render=spa) · [Web module](/libraries/web/)

## Rebuild and reload during development {#live-reload}

From the SDK root, start the debug development server.

```sh
cargo run --locked --offline -p ffcrate-web-storybook -- dev 127.0.0.1:0
```

Open the address printed by the server. Port `0` picks a free port, so another worktree can run the same command concurrently. To open Storybook from another device on your network, supply the development machine's LAN address and a port, and open the printed URL on that device.

If your Rust toolchain has no bundled WebAssembly linker, set `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_LINKER` to the absolute path of an installed `wasm-ld` before starting the server.

The server watches scene, SDK and asset sources and publishes a complete build after a successful export. The browser reloads its current URL, which starts a new Wasm session. If a build fails, the page keeps the last successful export and shows a notice while the compiler errors stay in the terminal. The development page skips service-worker registration. Use the release export to exercise offline installation.

## Keep the first render consistent {#hydration}

For SSR, render the initial HTML from the same route, theme, model data and node keys that the browser will read when hydrating. Run browser-only effects after mount. Give each server request its own state and keep responses with private data outside the public service-worker cache.

## Check an offline deployment {#offline}

Serve the app over HTTPS at its configured base path. Serve Wasm as `application/wasm`. Load a page and wait until the service worker controls it, then go offline and reload a public route. Reconnect, serve a new build and check that the new assets load. A worker controls only URLs within its scope, so repeat the check at the path you will deploy. [Service worker scope](https://web.dev/learn/pwa/service-workers#scope)

## Move to a native host {#mobile}

Use the native Storybook to check permissions, the on-screen keyboard and screen-reader actions. The phone preview helps with layout and safe areas. The device or simulator runs the platform integration. [Mobile host lesson](/guides/ship/mobile-host/)
