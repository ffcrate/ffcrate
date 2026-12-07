# FFCrate on iOS and Android

The mobile hosts keep the retained Rust scene, hooks, layout, gestures and animation engine. UIKit and Android Canvas draw text, custom fonts, images, vector paths and blur. The same scene owns navigation and portal state. UIKit and the Android framework provide input methods, document and photo pickers, the clipboard, browser handoff and deep links.

## Build and run

Use Xcode and the Rust Apple target for iOS 15 and later. Android API 26 and later uses a JDK, Android SDK, NDK, Android build tools and the selected Rust target. The example script defaults to the macOS Android Studio layout. Set `ANDROID_SDK_ROOT`, `ANDROID_NDK_HOME`, `FFCRATE_JAVA_DIR` and `FFCRATE_ANDROID_BUILD_TOOLS` for other installations.

The mobile debug build enables Rust optimization level 1 for the FFCrate core. Debug assertions, source-level debugging and DevTools remain available while measuring slow gestures.

Open a device in Xcode Device Hub or Simulator and a virtual device in Android Studio Device Manager. Use `xcrun simctl list devices booted` and `adb devices` to find their identifiers. Replace `IOS_SIMULATOR_ID` and `ANDROID_SERIAL` below with those values.

```sh
ios_app=$(./scripts/build-mobile-storybook.sh ios)
xcrun simctl install IOS_SIMULATOR_ID "$ios_app"
xcrun simctl launch --terminate-running-process IOS_SIMULATOR_ID local.factory.ffcrate.storybook

android_apk=$(./scripts/build-mobile-storybook.sh android)
adb -s ANDROID_SERIAL install -r "$android_apk"
adb -s ANDROID_SERIAL shell am start -W -n local.factory.ffcrate.storybook/dev.ffcrate.MobileActivity
```

Set `FFCRATE_ANDROID_ABI=x86_64` for an Intel emulator. For release, set `FFCRATE_MOBILE_PROFILE=release`. Android produces an aligned APK and signs it when `FFCRATE_ANDROID_SIGNING_KEYSTORE` is supplied. The `ios-device` target produces an arm64 bundle for signing and provisioning with an Apple development or distribution identity. Supply a compatible entitlement file through `FFCRATE_IOS_SIM_ENTITLEMENTS` to test entitlement-dependent APIs in the simulator.

If a simulator refuses to launch an older Storybook signed with custom entitlements, build with `FFCRATE_IOS_SIM_ENTITLEMENTS=` and install it again on the specified iOS simulator. On Android, `am start -W` confirms the Activity launch. Start the emulator with its window enabled to see the result.

In **Stories → Safe area**, compare the current content-root and system insets with `ViewportSnapshot::safe_area()`. Rotate the device to check that the snapshot revision and insets update together. The mobile hosts receive insets from UIKit and Android `WindowInsets`. They measure keyboard occlusion separately as part of `Dimensions::visible()`.

Debug Storybook exposes **Checks** for sandbox files, assets, cache, mapped storage, SQLite, device-level secrets, bitmap decoding and signed release verification. **Schedule job** submits a small OS background job that saves a completion timestamp in the sandbox cache.

## App setup

Enable the `mobile` Cargo feature and the service features your code uses. Start iOS on the main thread with `mobile::Application::run`. On Android, include the classes under [android/dev/ffcrate](../../crates/ffcrate/native/android/java/dev/ffcrate) and return an `AndroidSession` from the factory passed to `mobile::register_android` in `JNI_OnLoad`. The mobile Storybook provides both entry points. [Example source](../../apps/storybook/mobile/src/lib.rs)

Use `mobile::paths()` for app data, documents, cache and temporary files. `ChooseFiles` yields local sandbox copies. A save request yields a staging path. Write it and send `ExportDocuments` to show the system destination picker. Register deep-link schemes in the app manifest and use `DeepLinks` to validate the scheme, authority and route in Rust.

Use `mobile::background::register` at process entry and `schedule` to submit a single run. On Android, declare the JobService and set `dev.ffcrate.nativeLibrary` application metadata if your shared library uses a different name. On iOS, list each identifier in `BGTaskSchedulerPermittedIdentifiers` and declare the fetch background mode. The OS sets the execution window. Store results where the foreground scene can read them later and check `BackgroundContext::cancelled` during work. Running jobs and the desktop tray have different lifecycle guarantees. [Apple’s background scheduler](https://developer.apple.com/documentation/backgroundtasks/bgtaskscheduler), [Android JobService](https://developer.android.com/reference/android/app/job/JobService)

Applications can open several FFCrate windows with independent scene state, focus and scroll. On a phone, the host presents them in a stack over a single native surface. The desktop tray panel is available as an in-app auxiliary window. Native fullscreen uses the platform system-bar APIs.

## Development scene replacement

Use `./scripts/push-mobile-scene.sh ios DEVICE_ID` or `./scripts/push-mobile-scene.sh android SERIAL` to build and publish one replacement to an installed debug Storybook. Add `--watch` to publish whenever the Rust scene sources change.

Build a replacement with `./scripts/build-mobile-storybook.sh ios scene` or `./scripts/build-mobile-storybook.sh android scene`. The push script publishes it to the debug app's cache folder `ffcrate-live` as `scene-<sortable-revision>.dylib` on the iOS simulator or `scene-<sortable-revision>.so` on Android. It writes a temporary file before renaming it and marks the Android copy read-only. The host polls for completed files and records accepted or rejected replacements in `watch.log`. With the same ABI and widget keys, the host keeps serialized state, editor state and navigation.

Open **Dev menu** and scroll to **Fast Refresh** to see the staging directory and active scene. **Bundled scene** is the initial scene before a replacement is applied. Use the simulator UDID from `xcrun simctl list devices` or the serial from `adb devices` to choose the receiving app. Keep one publisher per device and run each watch command from its own worktree. `FFCRATE_MOBILE_TARGET_DIR` can move the intermediate build files. Give it a distinct directory per worktree if you set it.

Android checks the APK signing certificate when updating the installed host. To update the same debug app from another worktree, set `FFCRATE_ANDROID_DEBUG_KEYSTORE` to the existing debug key used for the first install. The default debug build creates it at `target/mobile/android/debug.keystore`. Worktrees can share that key while keeping their build outputs separate.

The app sandbox path comes from `xcrun simctl get_app_container booted local.factory.ffcrate.storybook data` on iOS and `adb shell run-as local.factory.ffcrate.storybook pwd` on Android. Device-signed iOS builds use the installed static scene. Release builds omit the scene loader.

## Updates and platform boundaries

- Android signed feeds use the `android-aarch64` or `android-x86_64` target and an APK. FFCrate verifies the signed index, size and SHA-256 before handing a package to Android's installer. Use `FFCRATE_ANDROID_SIDELOAD=1` only for distribution channels that allow the app to request package installation. Android owns user consent and validates the app ID and signing identity. Distribute Play builds through Play. [Android PackageInstaller](https://developer.android.com/reference/android/content/pm/PackageInstaller.Session)
- iOS signed feeds use the `ios-aarch64` target and an App Store listing URL. Call `Offer::app_store_url` and open the authenticated URL. The App Store handles installation. [Apple App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/)
- A physical-device pass is still needed for enrolled biometrics, third-party document providers, scheduled iOS background delivery and signed distribution. The Canvas hosts currently expose limited native accessibility semantics.
