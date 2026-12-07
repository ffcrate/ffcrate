# Build Night Signal

Build a music app with a searchable library, saved mixes and a player that keeps playing as you move between screens.

## Try the finished app {#result}

Choose `Listen now` to play Relay at Dusk. While it plays, select `Unwind`, open Glass Tide and choose `Save`. Open `Saved` to see Glass Tide. Relay at Dusk should still be playing. In the phone preview, drag the mini player up to reveal the timeline and playback controls.

## How to follow the course {#how-to-follow}

Start with the first lesson. Each checkpoint runs on its own from the same example in `examples/night-signal`. You will use `ffcrate::view!` for the interface and Rust for the app state, actions and requests to the host. The three audio clips and their covers are included.

You can try each checkpoint in your browser. To run it locally, install Rust and the native build tools for macOS or Windows. [Install Rust](https://www.rust-lang.org/tools/install)

## After the last lesson {#next}

Run the keyboard and accessibility tests, build the desktop app and export a page you can serve over HTTP. [Verify and ship Night Signal](/guides/ship/)

Build Field Notes to download a file, restore a draft after closing the app and handle a declined permission. [Build Field Notes](/guides/field-notes/)
