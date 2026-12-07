# Verify and ship Night Signal

Run the UI tests, build the desktop executable and export the first screen to HTML.

## Start with the completed example {#starting-point}

Use the `playback` checkpoint in the repository. It includes the complete app, so you can start here without taking the course. [Build Night Signal](/guides/start/)

## What each lesson checks {#host}

Start with the behavior tests. The desktop lesson builds an executable with the audio and covers. The web lesson exports the initial scene as HTML. On mobile, compare the phone preview with system input in the native Storybook.

## Test on the host you will ship {#boundary}

The headless tests exercise the search and back navigation. For release, inspect the dependency graph with your exact target and features, then check playback and keyboard focus in the installed app.
