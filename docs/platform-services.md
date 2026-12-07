# Platform services

Open **System services** in Storybook for device status, media, foreground location, motion sensors, screen controls and an offline map. The web story includes origin-private file storage. **Notifications**, **Deep links** and **Navigation** exercise the existing packages.

## Host contract

Send a typed `Request` from a scene with `commands.push(request.into())`. A host delivers `ActionKind::System` to the originating window with the action ID supplied in the request. Read it with `Action::system_reply()`. `Request::capabilities` reports which operations the host exposes. An operation can still require consent, hardware or a particular kind of window. A reply distinguishes `Ready`, `Unsupported`, `PermissionDenied`, `Cancelled` and `Failed`.

Native and web adapters use platform APIs and first-party Rust and JavaScript. An application can use the pixel, routing and cryptography primitives without a native UI host. On embedded targets the application supplies its own device services and entropy.

## Coverage

| Package | Implemented | Availability and limits |
| --- | --- | --- |
| Router | File routes, typed parameters, stateful stack, retained layouts, `routing::Target` and `routing::Inbox` | Scene and DOM. Use a configured custom scheme for native app links. Universal Links and Android App Links require deployment configuration. An inbox holds one protected destination in memory. |
| Video | Open and close, seek, mute, volume, rate, loop, playhead and buffering status, optional resume position | AVPlayer on Apple, platform video on Android, HTML video on web. Video uses a system player surface on native hosts. Inline native embedding, DRM, a cross-platform subtitle API and Windows playback are outside this surface. |
| Audio | Playback, recording, stop and cancel | Apple, Android and web. Windows media, cross-platform audio focus, lock-screen controls, and background audio sessions are separate capabilities. |
| Background | Desktop host workers, worklets, registered mobile handlers, one-shot or periodic system jobs | `BGTaskScheduler` on iOS, `JobScheduler` on Android. Start time depends on the system. Web Workers live within their browser context. |
| Battery | Optional charge fraction, battery state and low-power mode | Apple, Android, Windows and browsers exposing the Battery Status API. Some fields are unavailable on a desktop or in a browser. |
| Camera | Native photo and video capture and facing preference where supported. Camera preview in browsers | iOS and Android system capture UI. Browser camera requires a secure context. Native inline preview, barcode scanning and camera output controls need separate support. |
| Crypto | Streaming SHA-256, HMAC-SHA-256, HKDF-SHA-256, native and browser CSPRNG | Portable hashes and derivation. `secure_random` uses the OS with `std`; browser requests use Web Crypto. The package API covers these primitives. |
| Device | Platform, OS version, manufacturer, model, architecture, processor count and memory where available | Apple, Android, Windows and web. Unknown fields are absent or empty. No persistent device identifier is required. |
| File system | Native file handles, bounded reads, staged atomic replacement and bounded streaming copies. Binary browser read, write and delete | Native `ffcrate-files`. Browser OPFS is origin-scoped and supports files up to 48 KiB per system request. System pickers cover user-selected files separately. |
| Fingerprint | Build-input fingerprint, file and setting changes, and a separate `Policy::FingerprintOnly` for authentication | The build tool hashes explicitly declared inputs and settings, with an optional manifest. Strict biometric fingerprint is available on Apple with Touch ID. Android uses a system biometric policy and Windows uses Windows Hello owner verification. |
| Gyroscope | Latest timestamped angular speed in radians per second with controlled sampling | iOS, Android and browsers exposing device motion. Hardware and permission determine availability. |
| Image manipulation | RGBA crop, quarter turns, flip, fit, nearest and alpha-aware bilinear resize, PNG encoding | Portable pixel operations. `media::FileTransform` uses system codecs on Apple and Android and canvas on web. Source codec support depends on the host. |
| Intents | Android actions, data and MIME, optional package, typed extras and an activity result. System settings shortcuts | Android supports custom actions. iOS opens app settings. Windows opens known system settings. Outbound URL and inbound custom links use the router on desktop and mobile hosts. |
| Keep awake | Idempotent acquisition per owner, release on last owner and window close | Apple, Android, Windows and compatible browsers. Browsers can drop the lock when a document is hidden. |
| Live Photos | Export the still and paired motion resources. Play the pair in `PHLivePhotoView` | Apple Photos on macOS and iOS. Use `live_photo_with` to opt in to an iCloud download. Android Motion Photos and combining arbitrary files into an original pair are separate formats and workflows. |
| Localization | Locale preference resolution, catalog fallback, plural forms, number and date formatting, RTL | Ordered preferences select an available application bundle. Locale data covers the languages in `crates/foundation/i18n/locales.tsv`. |
| Location | Cached or fresh fix, timeout, accuracy, foreground watch and stop | Apple, Android and compatible browsers. Background tracking, geofencing and reverse geocoding are outside this API. |
| Maps | Web Mercator, antimeridian wrapping, coordinate picking, pan and anchored zoom, clipped raster tiles and custom markers | UI scene with a caller-provided raster tile URL template and visible attribution. An offline app can provide its own tiles. Routing, geocoding and vector styles need separate providers or engines. |
| System bars | Status appearance and visibility, navigation bar and home indicator preferences where applicable | iOS and Android. The platform controls transient bars, gesture handles and insets. |
| Sensors | Accelerometer, gyroscope, magnetic field, ambient light, pressure according to available hardware | iOS and Android, plus the browser motion subset. The client can read the newest sample instead of processing every device event. |
| Splash screen | Show and hide a host splash with `system::splash` | iOS and Android after native host creation. Platform launch-screen resources still cover the interval before host initialization. |
| Video thumbnails | Bounded frame extraction at a requested time | AVAssetImageGenerator, Android MediaMetadataRetriever and browser video/canvas. The source must be decodable and web sources need suitable CORS permissions. |
| Notifications | Local delivery, permission, scheduling on eligible hosts, actions and inventory, APNs registration and Web Push, short replay suppression | Apple, Android, Windows and web have different capability sets. Remote delivery depends on the configured transport and app identity. |
| Screen rotation | Viewport snapshots, orientation request, reset to system behavior | iOS, Android and compatible browsers. OS windowing policy and app configuration can prevent a lock. |
| Sharing | Outbound text, URLs and files, Android per-file read grants | Apple share sheet, Android chooser and Web Share where available. Inbound share targets and the Windows share UI are outside this API. |

## Requests and lifetimes

```rust
use ffcrate::{Action, WindowCommand, system::{Location, LocationOptions, Request, stop_location}};

const CAPABILITIES: u64 = 10;
const WATCH: u64 = 11;
const STOP: u64 = 12;

fn begin(commands: &mut Vec<WindowCommand>) {
    commands.push(Request::capabilities(CAPABILITIES).into());
}

fn watch_location(commands: &mut Vec<WindowCommand>) {
    commands.push(LocationOptions::default().watch(WATCH, 1_000).into());
}

fn location(action: &Action) -> Option<Location> {
    if action.id != WATCH { return None; }
    Location::from_reply(&action.system_reply()?)
}

fn stop(commands: &mut Vec<WindowCommand>) {
    commands.push(stop_location(STOP).into());
}
```

Use the same `Player` ID for operations on a player in one window. Pass the last `PlayerStatus::position_ms` through `PlaybackOptions::resume_at_ms` when changing a source with the same timeline. Close independent players when their view is no longer needed. Capture and transform results contain a temporary locator and MIME type. Copy a result into application storage before using it as a long-lived resource. Browser-created object URLs can be released with `WindowCommand::ReleaseFile`.

Render a generated still in JSX with `<Image src={output.locator} semantic={Semantic::FileImage} />`. On a web deployment with a Content Security Policy, allow `blob:` for `img-src` and `media-src` to display those in-memory resources.

Parse a native link with `DeepLinks::parse`, then submit `routing::Target::from(&link)` to `routing::Inbox::receive`. Supply a stable delivery ID from the application integration. `Decision::Wait` holds the target until the guard settles. Call `resume` when sign-in finishes and use `Target::recognize` with the app's route table.

Register each job at process entry with `mobile::background::register`. Submit it with `schedule` or `schedule_with`. iOS bundles list identifiers in `BGTaskSchedulerPermittedIdentifiers` and enable the appropriate `fetch` or `processing` background mode. Android registers `dev.ffcrate.BackgroundTasks` as a job service and declares `ACCESS_NETWORK_STATE` for jobs with connectivity constraints. Workers should check `BackgroundContext::cancelled()` between steps. Repeating jobs have a minimum interval of 15 minutes. iOS chooses each run and resubmits the requested recurrence on launch of the job.

## Permissions and deployment

- Apple bundles provide usage descriptions for requested capabilities, including camera, microphone, location, Photos, motion and Face ID where applicable. System APIs evaluate availability and approval at runtime.
- Android's motion and battery snapshots are hardware-dependent. Apps declare requested location and microphone permissions and the file-sharing provider where used. Permission should be requested from a visible foreground action.
- Web media, location, secure randomness and private storage depend on browser support and secure contexts. Sharing, wake locks and some screen or motion APIs require browser user activation. A tile provider needs an explicit URL and the attribution it requires.
- Notification transport, package identities, signing and platform permissions belong to the shipping application. [Notification setup](../crates/platform/notifications/README.md)

## Build fingerprints

```sh
cargo run --locked --offline -p ffcrate-fingerprint -- . \
  --input Cargo.lock --input Cargo.toml --input crates \
  --setting target=aarch64-apple-ios --setting profile=release --manifest
```

The digest covers sorted relative paths, file contents and caller-supplied settings. Include all first-party crates, build scripts, toolchain inputs, resources and settings that affect the artifact you compare. Add `--ignore` with a relative path to exclude generated inputs from a selected directory. The `Inputs` and `Manifest` API can report which files or settings changed. Symlinks and special files are rejected. Keep fingerprint input stable while reading. The package can identify source changes and serve as a build cache key. FFCrate's full OTA packages continue to use signed package verification.
