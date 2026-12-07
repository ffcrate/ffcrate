# Keep the player running between screens

Control an audio player through the host, show its position and keep it mounted while the screens above it change.

## Listen and navigate {#run}

```sh
cargo run --locked --offline -p ffcrate-night-signal -- playback
```

Choose `Listen now` on Relay at Dusk. The time and progress bar should advance. Open Glass Tide while it plays. The deck stays below the scroll area. Pause, drag the timeline to a new position, then resume to hear the clip from there. Expand the player to switch tracks or skip five seconds at a time.

## Open the WAV file {#open}

The scene sends a `Player::open` request with the path to the bundled WAV file. The native host opens it with the platform's media API. In the browser preview, Web Audio plays the clip. Both send playback status back to the scene.

{{source src/playback.rs#open-audio}}

## Update the time and progress bar {#status}

`PlayerStatus` reports elapsed time, duration and whether the player is running. The native host polls for the position during playback. The browser reads it from its audio clock. If you switch tracks before a reply arrives, the scene uses the command ticket to ignore that old reply.

{{source src/playback.rs#status}}

## Fit the controls to the window {#layout}

On a phone, the mini player sits above the tabs. Tap its artwork or drag it up to open the full player over a blurred background. Drag the cover or header down, or choose `Minimize player` to close it. On a wide screen, the fixed deck has its own timeline and the full player opens at the right edge. Click the shaded area outside the panel or choose its close button to dismiss it.

{{source src/playback.rs#deck}}

## Let the player follow a drag {#gesture}

Track the finger's vertical offset while it moves. On release, snap back after a short drag or close after a longer pull or downward flick. The timeline handles its horizontal drag separately and submits the seek position when you release. [Accessible seek slider](https://www.w3.org/WAI/ARIA/apg/patterns/slider/examples/slider-seek/)

{{source src/panel.rs#panel-layout}}

{{source src/panel.rs#panel-gesture}}

## Seek to the position on the timeline {#seek}

Convert the pointer's position within the timeline to a fraction of its width. Multiply by the clip duration to show where it would seek. On release, send `Control::SeekMillis` and use the next status reply as the actual position. If the drag is cancelled, clear the preview and show the current position again.

{{source src/playback.rs#seek}}

## Check playback during navigation {#exercise}

Play a mix, save another and open `Saved`. Skip to the next track without leaving the saved library. The title should change and playback should restart at the beginning of the new clip. [Continue to UI tests](/guides/ship/verify/)
