#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
target_dir=${CARGO_TARGET_DIR:-${CARGO_BUILD_TARGET_DIR:-target}}
case "$target_dir" in
    /*) ;;
    *) target_dir="$PWD/$target_dir" ;;
esac
export CARGO_TARGET_DIR="$target_dir"
profile=debug
launch=yes
for option in "$@"; do
    case "$option" in
        --build-only) launch=no ;;
        --release) profile=release ;;
        *) printf 'Unknown option %s\n' "$option" >&2; exit 2 ;;
    esac
done
version=${FFCRATE_OTA_VERSION-0.1.0}
case "$version" in
    ''|*[!0123456789.]*) printf 'Invalid FFCRATE_OTA_VERSION\n' >&2; exit 2 ;;
esac
short_version=$(printf '%s' "$version" | cut -d. -f1-3)
if [ "$profile" = release ]; then
    cargo build --locked --offline --release --no-default-features -p ffcrate-gallery
    bundle="$target_dir/release/FFCrate Storybook.app"
else
    cargo build --locked --offline -p ffcrate-gallery
    bundle="$target_dir/FFCrate Storybook.app"
fi

mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
staged_executable=$(mktemp "$bundle/Contents/MacOS/ffcrate-gallery.XXXXXX")
trap 'rm -f "$staged_executable"' EXIT
cp "$target_dir/$profile/ffcrate-gallery" "$staged_executable"
chmod 755 "$staged_executable"
mv -f "$staged_executable" "$bundle/Contents/MacOS/ffcrate-gallery"
cp apps/storybook/assets/press.png apps/storybook/assets/ffcrate-display.ttf apps/storybook/assets/ffcrate-nav.ttf \
    apps/storybook/assets/ffcrate-controls.ttf apps/storybook/assets/sample-motion.mp4 apps/storybook/assets/sample-report.pdf \
    apps/storybook/assets/sample-tone.wav "$bundle/Contents/Resources/"
mkdir -p "$bundle/Contents/Resources/brand"
cp assets/brand/ffcrate-64.png "$bundle/Contents/Resources/brand/"
cp assets/brand/ffcrate.icns "$bundle/Contents/Resources/FFCrate.icns"
cat > "$bundle/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>ffcrate-gallery</string>
  <key>CFBundleIdentifier</key><string>local.factory.ffcrate.storybook</string>
  <key>CFBundleName</key><string>FFCrate Storybook</string>
  <key>CFBundleDisplayName</key><string>FFCrate Storybook</string>
  <key>CFBundleIconFile</key><string>FFCrate.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleURLTypes</key>
  <array><dict>
    <key>CFBundleURLName</key><string>local.factory.ffcrate.storybook</string>
    <key>CFBundleURLSchemes</key><array><string>local.factory.ffcrate.storybook</string></array>
  </dict></array>
  <key>CFBundleShortVersionString</key><string>$short_version</string>
  <key>CFBundleVersion</key><string>$short_version</string>
  <key>CFBundleDocumentTypes</key><array><dict>
    <key>CFBundleTypeName</key><string>PDF Document</string>
    <key>CFBundleTypeRole</key><string>Viewer</string>
    <key>LSItemContentTypes</key><array><string>com.adobe.pdf</string></array>
    <key>LSHandlerRank</key><string>Alternate</string>
  </dict></array>
  <key>FFCrateShareRoute</key><string>local.factory.ffcrate.storybook://app/files-and-transfers/</string>
  <key>NSCameraUsageDescription</key><string>Show a camera preview when requested in Storybook.</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Record audio in the Storybook example.</string>
  <key>NSSpeechRecognitionUsageDescription</key><string>Transcribe speech in the Storybook example.</string>
  <key>NSContactsUsageDescription</key><string>Read contacts you approve in the Storybook example.</string>
  <key>NSCalendarsUsageDescription</key><string>Read calendar events in the Storybook example.</string>
  <key>NSCalendarsFullAccessUsageDescription</key><string>Read calendar events in the Storybook example.</string>
  <key>NSLocationUsageDescription</key><string>Show the location returned by the device API.</string>
  <key>NSPhotoLibraryUsageDescription</key><string>Open Live Photo resources selected by the application.</string>
</dict>
</plist>
PLIST
codesign --force --sign - "$bundle"
if [ "$launch" = yes ]; then
    open -n "$bundle"
fi
