# Check the phone layout and native input

Try the compact player in the browser, then check system keyboard and navigation in the native Storybook.

## Check the compact layout {#preview}

In the finished checkpoint, switch between the iOS and Android profiles. Start a mix, scroll the library and open Glass Tide. The cover sits above the text, the catalog uses rows and the player remains below the scroll area. [Night Signal preview](/guides/start/playback/#preview)

## Launch the native Storybook {#native}

On macOS, install Xcode and the Rust target for your simulator's architecture. Start the simulator and confirm it is running with `xcrun simctl list devices booted`. [Run on a simulator](https://developer.apple.com/documentation/xcode/running-your-app-in-simulator-or-on-a-device)

```sh
ios_app=$(./scripts/build-mobile-storybook.sh ios)
xcrun simctl install booted "$ios_app"
xcrun simctl launch --terminate-running-process booted local.factory.ffcrate.storybook
```

For Android, install a JDK, the SDK platform and build tools, and NDK 27.1.12297006. Set `ANDROID_SDK_ROOT`. Set `ANDROID_NDK_HOME` if the NDK is in a custom directory. Find the emulator serial with `adb devices` and replace `ANDROID_SERIAL` below. For an Intel emulator, set `FFCRATE_ANDROID_ABI=x86_64` before building. [Android Debug Bridge](https://developer.android.com/tools/adb)

```sh
android_apk=$(./scripts/build-mobile-storybook.sh android)
adb -s ANDROID_SERIAL install -r "$android_apk"
adb -s ANDROID_SERIAL shell am start -W -n local.factory.ffcrate.storybook/dev.ffcrate.MobileActivity
```

Night Signal ships a desktop entry point. For mobile checks, open `Navigation` in the native Storybook to test the system Back action, or `Chat composer` to test focus and the software keyboard. [Mobile host guide](/guides/web/#mobile)

## Check a system interaction {#check}

In `Chat composer`, focus the input at the bottom and rotate the device with the keyboard open. Check that you can still see what you type. On Android, press Back and observe how the keyboard closes. If you port Night Signal itself, run an additional check for safe areas, interruption of audio and the platform screen reader.
