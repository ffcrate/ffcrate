# Night Signal

The FFCrate quick start builds this listening room in six checkpoints. It uses three original synthesized WAV excerpts and original generated cover art. Audio, search, saves and navigation work with local data.

```sh
cargo run --locked --offline -p ffcrate-night-signal -- first-window
cargo run --locked --offline -p ffcrate-night-signal -- playback
cargo test --locked --offline -p ffcrate-night-signal --test listening_flow
```

The other checkpoints are `components`, `actions`, `search` and `navigation`. Run the desktop app on macOS or Windows. With no argument it opens the completed room. Its media assets are bundled in the executable. Saved mixes live in the current window's model.

```sh
cargo run --locked --offline -p ffcrate-night-signal --no-default-features --features web --bin night-signal-html -- target/night-signal-web
```

Open `target/night-signal-web/index.html` for a static copy of the initial scene and its local covers. The documentation preview pairs the scene with a live browser audio host.
