#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
variant=${1:-}
profile=${FFCRATE_MOBILE_PROFILE:-debug}
product=${2:-app}
cargo_bin=${FFCRATE_DEV_CARGO:-cargo}
version=${FFCRATE_OTA_VERSION:-0.1.0}
case "$version" in
    *[!0123456789.]*|.*|*.|*..*) printf 'Invalid FFCRATE_OTA_VERSION\n' >&2; exit 2 ;;
esac
case "$variant" in
    ios|ios-device|android) ;;
    *) printf '%s\n' 'Usage: build-mobile-storybook.sh ios|ios-device|android [app|scene]' >&2; exit 2 ;;
esac
case "$profile" in
    debug) cargo_profile=dev ;;
    release) cargo_profile=release ;;
    *) printf '%s\n' 'FFCRATE_MOBILE_PROFILE must be debug or release.' >&2; exit 2 ;;
esac
package_name=ffcrate-mobile-storybook
if [ "$product" = scene ]; then
    if [ "$profile" != debug ] || [ "$variant" = ios-device ]; then
        printf '%s\n' 'Scene replacement targets the iOS simulator and development Android builds.' >&2
        exit 2
    fi
    package_name=ffcrate-gallery-live-scene
elif [ "$product" != app ]; then
    printf '%s\n' 'Select app or scene.' >&2; exit 2
fi

root=$(pwd)
properties=$("$cargo_bin" run --quiet --locked --offline -p ffcrate-build-properties --bin ffcrate-build-properties)
read -r ios_minimum api sdk_target sdk_compile <<EOF
$properties
EOF
output_base=${FFCRATE_MOBILE_OUTPUT:-"$root/target/mobile"}
mkdir -p "$output_base"
output_base=$(cd "$output_base" && pwd)
output="$output_base/$variant/$profile"
toolchain=${FFCRATE_MOBILE_TARGET_DIR:-"$root/target/mobile-toolchain"}/$variant
mkdir -p "$output"
mkdir -p "$toolchain"
toolchain=$(cd "$toolchain" && pwd)

build_rust() {
    rust_target=$1
    shift
    if [ "$cargo_profile" = dev ]; then
        # Keep debug assertions and source information while profiling the renderer.
        set -- --config 'profile.dev.package.ffcrate.opt-level=1' "$@"
        if [ "$product" = app ] && [ "${FFCRATE_MOBILE_AGENT:-0}" = 1 ]; then
            set -- --features agent "$@"
        fi
    fi
    for library in "$(rustc --print target-libdir --target "$rust_target")"/libstd-*.rlib; do
        if [ -f "$library" ]; then
            "$cargo_bin" build --locked --offline -p "$package_name" --target "$rust_target" \
                --target-dir "$toolchain" --profile "$cargo_profile" "$@"
            return
        fi
    done
    sysroot=$(rustc --print sysroot)
    vendor="$sysroot/lib/rustlib/src/rust/library/vendor"
    if [ ! -d "$vendor" ]; then
        printf 'Install the Rust target %s before building.\n' "$rust_target" >&2
        exit 1
    fi
    RUSTC_BOOTSTRAP=1 "$cargo_bin" -Z build-std=std,panic_abort build \
        --config 'source.crates-io.replace-with="ffcrate-rust-sysroot"' \
        --config "source.ffcrate-rust-sysroot.directory=\"$vendor\"" \
        --locked --offline -p "$package_name" --target "$rust_target" \
        --target-dir "$toolchain" --profile "$cargo_profile" "$@"
}

copy_assets() {
    destination=$1
    phone_dir=$("$cargo_bin" metadata --locked --offline --no-deps --format-version 1 | python3 -c '
import json, pathlib, sys
phone = next(p for p in json.load(sys.stdin)["packages"] if p["name"] == "ffcrate-phone")
print(pathlib.Path(phone["manifest_path"]).parent)
')
    mkdir -p "$destination/brand" "$destination/licenses/phone"
    cp apps/storybook/assets/press.png apps/storybook/assets/ffcrate-display.ttf apps/storybook/assets/ffcrate-nav.ttf \
        apps/storybook/assets/ffcrate-controls.ttf apps/storybook/assets/sample-motion.mp4 apps/storybook/assets/sample-report.pdf \
        apps/storybook/assets/sample-tone.wav "$destination/"
    cp assets/brand/ffcrate-64.png "$destination/brand/"
    cp LICENSE "$destination/licenses/"
    cp "$phone_dir/NOTICE.md" "$phone_dir/LICENSE-APACHE" "$phone_dir/LICENSE-regions-MIT" "$destination/licenses/phone/"
}

if [ "$variant" != android ]; then
    case "$variant:$(uname -m)" in
        ios:arm64) ios_target=aarch64-apple-ios-sim ;;
        ios:x86_64) ios_target=x86_64-apple-ios ;;
        ios-device:*) ios_target=aarch64-apple-ios ;;
    esac
    if [ "$product" = scene ]; then
        IPHONEOS_DEPLOYMENT_TARGET="$ios_minimum" build_rust "$ios_target" --lib --features live
        printf '%s\n' "$toolchain/$ios_target/$profile/libffcrate_gallery_live_scene.dylib"
        exit
    fi
    if [ "${FFCRATE_ENABLE_AGE_RANGE:-0}" = 1 ]; then
        IPHONEOS_DEPLOYMENT_TARGET="$ios_minimum" build_rust "$ios_target" --bin ffcrate-mobile-storybook --features age-range
    else
        IPHONEOS_DEPLOYMENT_TARGET="$ios_minimum" build_rust "$ios_target" --bin ffcrate-mobile-storybook
    fi
    bundle="$output/FFCrate Storybook.app"
    mkdir -p "$bundle"
    cp "$toolchain/$ios_target/$profile/ffcrate-mobile-storybook" "$bundle/"
    cp apps/storybook/mobile/ios/Info.plist "$bundle/"
    short_version=$(printf '%s' "$version" | cut -d. -f1-3)
    /usr/bin/plutil -replace CFBundleShortVersionString -string "$short_version" "$bundle/Info.plist"
    python3 scripts/validate-native-manifest.py ios "$bundle/Info.plist" camera speech contacts calendar background-audio
    copy_assets "$bundle/assets"
    cp assets/brand/ffcrate-150.png "$bundle/FFCrateIcon@2x.png"
    cp assets/brand/ffcrate-192.png "$bundle/FFCrateIcon@3x.png"
    if [ "$variant" = ios-device ]; then
        printf '%s\n' 'Device bundle ready for Xcode signing and provisioning.' >&2
    elif [ -n "${FFCRATE_IOS_SIM_ENTITLEMENTS:-}" ]; then
        codesign --force --sign - --entitlements "$FFCRATE_IOS_SIM_ENTITLEMENTS" "$bundle" >&2
    else
        codesign --force --sign - "$bundle" >&2
    fi
    printf '%s\n' "$bundle"
    exit
fi

sdk=${ANDROID_SDK_ROOT:-${ANDROID_HOME:-"$HOME/Library/Android/sdk"}}
ndk=${ANDROID_NDK_HOME:-"$sdk/ndk/27.1.12297006"}
build_tools=${FFCRATE_ANDROID_BUILD_TOOLS:-"$sdk/build-tools/36.0.0"}
platform=${FFCRATE_ANDROID_PLATFORM:-"$sdk/platforms/android-$sdk_compile/android.jar"}
java_dir=${FFCRATE_JAVA_DIR:-${JAVA_HOME:-"/Applications/Android Studio.app/Contents/jbr/Contents/Home"}}
java="$java_dir/bin/java"
abi=${FFCRATE_ANDROID_ABI:-arm64-v8a}
case "$abi" in
    arm64-v8a) android_target=aarch64-linux-android ;;
    x86_64) android_target=x86_64-linux-android ;;
    *) printf '%s\n' 'FFCRATE_ANDROID_ABI must be arm64-v8a or x86_64.' >&2; exit 2 ;;
esac
case "$(uname -s)" in
    Darwin) ndk_host=darwin-x86_64 ;;
    Linux) ndk_host=linux-x86_64 ;;
    *) printf '%s\n' 'Use a macOS or Linux Android SDK host.' >&2; exit 2 ;;
esac
compiler="$ndk/toolchains/llvm/prebuilt/$ndk_host/bin/$android_target$api-clang"
for required in "$compiler" "$build_tools/aapt2" "$build_tools/lib/d8.jar" "$build_tools/lib/apksigner.jar" "$java" "$platform"; do
    if [ ! -e "$required" ]; then
        printf 'Missing toolchain file %s\n' "$required" >&2
        exit 1
    fi
done
if [ "$product" = scene ]; then
    set -- --lib --features live
else
    set -- --lib
fi
case "$abi" in
    arm64-v8a)
        CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$compiler" \
        CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-Clink-arg=-Wl,-z,max-page-size=16384" \
        build_rust "$android_target" "$@" ;;
    x86_64)
        CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$compiler" \
        CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS="-Clink-arg=-Wl,-z,max-page-size=16384" \
        build_rust "$android_target" "$@" ;;
esac
if [ "$product" = scene ]; then
    printf '%s\n' "$toolchain/$android_target/$profile/libffcrate_gallery_live_scene.so"
    exit
fi

package="$output/package"
classes="$output/classes"
resources="$output/res/drawable-nodpi"
mkdir -p "$package/lib/$abi" "$classes" "$resources"
cp "$toolchain/$android_target/$profile/libffcrate_mobile_storybook.so" "$package/lib/$abi/"
if [ "$profile" = release ]; then
    "$(dirname "$compiler")/llvm-strip" --strip-unneeded "$package/lib/$abi/libffcrate_mobile_storybook.so"
fi
copy_assets "$output/assets/ffcrate"
cp assets/brand/ffcrate-192.png "$resources/ffcrate.png"

"$java_dir/bin/javac" --release 8 -Xlint:-options -classpath "$platform" -d "$classes" \
    crates/ffcrate/native/android/java/dev/ffcrate/*.java
"$java" -cp "$build_tools/lib/d8.jar" com.android.tools.r8.D8 \
    --min-api "$api" --lib "$platform" --output "$package" "$classes"/dev/ffcrate/*.class
"$build_tools/aapt2" compile "$resources/ffcrate.png" -o "$output"
"$build_tools/aapt2" compile --dir crates/platform/widgets/android/res -o "$output/ffcrate-widgets.zip"
manifest="$output/AndroidManifest.xml"
if [ "$profile" = debug ]; then
    sed 's/android:allowBackup="false"/android:allowBackup="false" android:debuggable="true"/' \
        apps/storybook/mobile/android/AndroidManifest.xml > "$manifest"
else
    cp apps/storybook/mobile/android/AndroidManifest.xml "$manifest"
fi
if [ "${FFCRATE_ANDROID_SIDELOAD:-0}" = 1 ]; then
    sed 's,<!-- Optional sideload permission -->,<uses-permission android:name="android.permission.REQUEST_INSTALL_PACKAGES" />,' \
        "$manifest" > "$manifest.sideload"
    mv "$manifest.sideload" "$manifest"
fi
python3 scripts/validate-native-manifest.py android "$manifest" camera speech contacts calendar share-target screenshot-observation screen-capture widgets picture-in-picture
"$build_tools/aapt2" link -I "$platform" --manifest "$manifest" \
    --min-sdk-version "$api" --target-sdk-version "$sdk_target" --version-code 1 --version-name "$version" \
    -A "$output/assets" -o "$output/unaligned.apk" "$output/drawable-nodpi_ffcrate.png.flat" -R "$output/ffcrate-widgets.zip"
(cd "$package" && zip -q -0 "$output/unaligned.apk" classes.dex "lib/$abi/libffcrate_mobile_storybook.so")
"$build_tools/zipalign" -f -P 16 4 "$output/unaligned.apk" "$output/unsigned.apk"

apk="$output/ffcrate-storybook.apk"
signer="$build_tools/lib/apksigner.jar"
if [ -n "${FFCRATE_ANDROID_SIGNING_KEYSTORE:-}" ]; then
    "$java" -jar "$signer" sign --ks "$FFCRATE_ANDROID_SIGNING_KEYSTORE" --out "$apk" "$output/unsigned.apk"
elif [ "$profile" = debug ]; then
    if [ -n "${FFCRATE_ANDROID_DEBUG_KEYSTORE:-}" ]; then
        key="$FFCRATE_ANDROID_DEBUG_KEYSTORE"
        if [ ! -f "$key" ]; then
            printf 'Debug keystore not found at %s\n' "$key" >&2
            exit 2
        fi
    else
        key="$root/target/mobile/android/debug.keystore"
        if [ ! -f "$key" ]; then
            mkdir -p "$(dirname "$key")"
            "$java_dir/bin/keytool" -genkeypair -keystore "$key" -storepass android -keypass android \
                -alias androiddebugkey -dname 'CN=FFCrate Local Debug' -keyalg RSA -keysize 2048 -validity 3650
        fi
    fi
    "$java" -jar "$signer" sign --ks "$key" --ks-pass pass:android --out "$apk" "$output/unsigned.apk"
else
    printf '%s\n' "$output/unsigned.apk"
    exit
fi
"$java" -jar "$signer" verify "$apk"
printf '%s\n' "$apk"
