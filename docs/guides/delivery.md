# Releases and OTA

Choose a desktop package, sign it and test an update from the previous release.

## Record what you are building {#release-inputs}

Record the Cargo package, binary, target, version and enabled features. Inspect the normal and build dependencies for that configuration. After testing locally, sign the artifact with the platform identity you will use for distribution. [Desktop release lesson](/guides/ship/desktop-release/) · [Apple notarization](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)

## Choose an installer {#formats}

| Format | Contents | First check |
| --- | --- | --- |
| Portable | The app and its resources | Launch from a fresh directory |
| Online | An installer that fetches the signed package | Install while one mirror is unavailable |
| Offline | An installer that contains the signed package | Install while disconnected |

Run the pack tool's help for the arguments supported by your checkout.

```sh
cargo run --locked --offline -p ffcrate-pack --bin ffcrate-pack -- --help
```

## Test an update from the previous release {#ota}

Put the signed package and matching release index on each HTTPS source. A static HTTPS host can serve both files. With mirrors on different versions, verify that the updater picks the newest eligible package and rejects an invalid signature. Start from the previous installed build and check that your settings survive an update and a failed installation. [OTA configuration](/libraries/ota/) · [Packaging](/libraries/pack/)

## Check the selected OS {#platform}

Test the installed package on each supported desktop OS. For mobile, use the selected distribution channel and check its required capabilities. For web, test on the deployment origin and confirm that the service worker updates cached assets. [Web export](/guides/web/#offline) · [Mobile host](/guides/ship/mobile-host/)
