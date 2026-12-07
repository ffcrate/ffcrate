# Run the first window

Open Night Signal and see how a Rust scene supplies the contents of a native window.

## Launch the checkpoint {#run}

Run the command from the FFCrate repository with stable Rust. On macOS, install the Xcode command-line tools. On Windows, install the MSVC Rust toolchain and the C++ build tools. [Install Rust](https://www.rust-lang.org/tools/install)

```sh
cargo run --locked --offline -p ffcrate-night-signal -- first-window
```

A window opens with Relay at Dusk beside a photo of a radio telescope. Narrow the window until the photo moves above the title. The argument after `--` tells the example to run this checkpoint.

## Connect the scene to the window {#entry}

`Application` starts the native host with your scene. `WindowSpec` sets the starting size and title. As the host processes events, it gives `Scene::view` the window and route to render.

{{source src/main.rs#run-window}}

## Size the scroll area {#tree}

In `artwork.rs`, the header, scroll area and optional player sit in a column. The scroll area takes the remaining height with `flex(1.0)`. When the library grows, its cards scroll within that space and the player stays visible below it.

{{source src/artwork.rs#shell}}

Change the scroll area's outer padding from `16.0` to `24.0` and rerun. The featured card should move inward on both sides while the header stays put.

## Create a separate project {#own-project}

Run the project generator when you want a separate app. It creates an application and Storybook that use the same local UI library. You can continue the course in the Night Signal example.

```sh
tools/agent/ffcrate-agent new listening-app --directory ../listening-app
cd ../listening-app
cargo run --locked --offline
```

From PowerShell, invoke the generator with `python tools/agent/ffcrate-agent new listening-app --directory ../listening-app`. [Project structure](/guides/project-structure/)
