#!/bin/sh
set -eu

if [ "$#" -ne 2 ]; then
    printf 'Usage: sh scripts/ota/package-macos.sh VERSION OUTPUT.pkg\n' >&2
    exit 2
fi

: "${FFCRATE_MAC_APP_IDENTITY:?Set the Developer ID Application signing identity}"
: "${FFCRATE_MAC_INSTALLER_IDENTITY:?Set the Developer ID Installer signing identity}"
: "${FFCRATE_MAC_NOTARY_PROFILE:?Set the notarytool keychain profile}"

export FFCRATE_OTA_VERSION="$1"
case "$2" in /*) output=$2 ;; *) output="$PWD/$2" ;; esac
case "$output" in *.pkg) ;; *) printf 'Output must end in .pkg\n' >&2; exit 2 ;; esac
cd "$(dirname "$0")/../.."
./scripts/open-storybook-macos.sh --release --build-only
app="$PWD/target/release/FFCrate Storybook.app"
work=$(mktemp -d "${TMPDIR:-/tmp}/ffcrate-pkg.XXXXXXXX")
trap 'rm -f "$work/FFCrate Storybook.pkg"; rmdir "$work"' EXIT
pkg="$work/FFCrate Storybook.pkg"

/usr/bin/codesign --force --options runtime --timestamp --sign "$FFCRATE_MAC_APP_IDENTITY" "$app"
/usr/bin/codesign --verify --strict "$app"
/usr/bin/productbuild --component "$app" /Applications --sign "$FFCRATE_MAC_INSTALLER_IDENTITY" "$pkg"
xcrun notarytool submit "$pkg" --keychain-profile "$FFCRATE_MAC_NOTARY_PROFILE" --wait
xcrun stapler staple "$pkg"
/usr/sbin/pkgutil --check-signature "$pkg"
/usr/sbin/spctl --assess --type install "$pkg"
mkdir -p "$(dirname "$output")"
mv -f "$pkg" "$output"
