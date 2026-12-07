# Platform extensions

## Application data and embedding

Use `ffcrate-blob` for immutable bytes, MIME types, zero-copy slices and bounded I/O. `ffcrate-application` reads installed application identity and build metadata through the host. Windows reads the installed package's identity and version for MSIX. Standalone Windows builds can set `FFCRATE_APPLICATION_ID`, `FFCRATE_APPLICATION_NAME`, `FFCRATE_APPLICATION_VERSION` and `FFCRATE_BUILD_NUMBER` at build time. Call `ffcrate_constants::constants!()` in the application crate for its package, build, channel and debug flag.

`ffcrate-build-properties` validates `FFCRATE_IOS_MINIMUM`, `FFCRATE_ANDROID_MINIMUM`, `FFCRATE_ANDROID_TARGET_SDK` and `FFCRATE_ANDROID_COMPILE_SDK` before the mobile build.

See [application services, graphics and release diagnostics](application-services.md) for native declarations, durable downloads, share targets, local speech and the verification matrix.

`ffcrate-brownfield::Embedded` runs a scene on a host-owned Canvas. UIKit applications can retain an `IosAttachment` from `Application::attach_ios` and forward URL callbacks through `IosAttachment::open_url`. Android activities can subclass `MobileActivity` and override `mountFFCrate` to place the view in their own layout. `scripts/package-brownfield.sh` assembles an XCFramework or AAR from the application's compiled artifacts.

## Connectivity and device services

`ffcrate-network` offers a snapshot and one change subscription per window. Internet validation is distinct from the installed network path. Apple and browsers can report unknown internet availability with an active path. An HTTPS probe returns HTTP status and elapsed time. The `graphql` feature adds a read-only `__typename` probe. A successful response needs a GraphQL `data` object and no errors. These requests omit application credentials.

| Service | Host behavior |
| --- | --- |
| Brightness | iOS screen, Android window and Windows monitors exposing DDC/CI controls |
| Cellular | Android and iOS, with absent fields when the OS withholds radio or operator details |
| Hinge | Android hinge-angle sensor where present. Read through `Sensor::Hinge` |
| Pedometer | Core Motion history on iOS. Android supplies a cumulative hardware count via `Steps::since(action, 0)` and requires activity recognition permission on newer OS versions |
| Tracking Transparency | iOS status and prompt. The application supplies `NSUserTrackingUsageDescription` |
| Age Range | iOS 26+ with the `apple-age-range` feature and the application's entitlement |
| App Integrity | Apple App Attest key, attestation and assertion requests on supported devices. Verify responses on the application's server against its challenge and registered application identity |
| Haptics | Typed selection, impacts and notifications. Effects follow device hardware and system preferences |

Play Age Signals and Play Integrity require Google's client SDK and project configuration. Those integrations are outside the first-party host implementation.

## OAuth callback

Construct `ffcrate_auth_session::Sessions` with a path in the application's private directory and its application ID. Begin a session from a user action, open its `authorization_url` via `WindowCommand::OpenBrowser` and retain the returned attempt ID for cancellation. Configure the same redirect in the provider and in the host's registered application links.

After launch or resume, pass the raw `ActionKind::DeepLink` value to `Sessions::complete`. It validates the callback and consumes the durable session before returning an authorization code and verifier. Send the code exchange over HTTPS using `Code::exchange_form`. Provider-specific login, account linking and token storage remain application decisions.

## Video, PDF and snapshots

- Enable `audio` or `video` independently. `ffcrate-media` holds camera and image operations. A `Node::video_surface(player)` is matched to its player within the same window. Apple, Android, Windows with Media Foundation and the browser attach video to this surface. Pause, seek, resume and fullscreen are explicit player requests. On Windows, Escape returns the player to its inline position.
- `ffcrate-pdf` inspects local PDFs and rasterizes individual pages to bounded PNG images using the native PDF engine on Apple, Android and Windows. Display the output with a JSX `<Image>` and build controls around the page index. Web applications can open a PDF URL in the browser viewer.
- `ffcrate-print` presents the native print workflow for a local PDF. Windows dispatches the registered PDF print handler. On the web, printing a PDF uses the browser viewer's print controls.
- `ffcrate-snapshot` captures the visible rectangle of an explicitly keyed component. Native hosts capture window pixels. DOM capture uses a bounded styled copy of the selected subtree. Display a returned browser image with `<Image src={output.locator} semantic={Semantic::FileImage} />` and pass its old locator to `WindowCommand::ReleaseFile` when you replace it. Protected content, embedded frames and external images follow host capture restrictions.

## Accessibility

Canvas exposes a hierarchy from the currently presented scene, including role, label, value, bounds, enabled, checked and focus state. Set `accessible_name` on icon-only JSX controls and use labeled fields. Native actions go through existing focus, editing, scroll and press handling. Android exports virtual descendants through `AccessibilityNodeProvider`. Apple exports accessibility elements for UIKit and AppKit. Windows answers UI Automation queries with a fragment and exposes Invoke, Value and Toggle patterns.

Documentation links to the web Storybook under `/playground/`. The Storybook toolbar has a **Documentation** button. It opens the site's home page in the embedded export. Standalone builds can set `FFCRATE_DOCS_URL` to an HTTPS or local development address.
