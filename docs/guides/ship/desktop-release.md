# Build a desktop release

Build Night Signal with its covers and audio, then check the dependencies for your release target.

## Build and launch {#build}

```sh
cargo build --locked --offline --release -p ffcrate-night-signal --no-default-features --features desktop --bin night-signal
```

Run `target/release/night-signal` on macOS or `target\release\night-signal.exe` on Windows. With no arguments, it opens the completed app. The executable contains the covers and audio. On launch it extracts them to a temporary directory for the system media APIs. A normal exit removes that directory.

## Check the release dependencies {#graph}

```sh
cargo tree --locked --offline -p ffcrate-night-signal --no-default-features --features desktop -e normal,build
```

The normal and build dependencies should all point to workspace packages. Testkit is a development dependency. Pass `--target` for the machine where you plan to install the release. [Cargo dependency graphs](https://doc.rust-lang.org/cargo/commands/cargo-tree.html)

## Prepare the package for delivery {#package}

Test the local executable first. Then give the app a stable package identifier, choose an installer or portable package and sign what you will distribute. On a clean machine, verify that it installs, plays a mix, exits and updates. [Releases and OTA](/guides/delivery/) · [Packaging](/libraries/pack/)
