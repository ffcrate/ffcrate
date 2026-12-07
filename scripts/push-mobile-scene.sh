#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
variant=${1:-}
device=${2:-}
if [ -z "$device" ] || [ "$#" -gt 3 ] || { [ "$#" -eq 3 ] && [ "$3" != --watch ]; }; then
    printf '%s\n' 'Usage: push-mobile-scene.sh ios|android DEVICE_ID [--watch]' >&2
    exit 2
fi
case "$variant" in
    ios|android) ;;
    *) printf '%s\n' 'Choose ios or android.' >&2; exit 2 ;;
esac

if [ "${3:-}" = --watch ]; then
    exec python3 - "$variant" "$device" <<'PY'
from pathlib import Path
import subprocess
import sys
import time

def snapshot():
    files = [Path("Cargo.toml"), Path("Cargo.lock"), Path(".cargo/config.toml")]
    for directory in ("crates", "db", "files", "phone", "tools/icon-font", "tools/preview",
                      "apps/storybook/scene", "apps/storybook/dev-scene"):
        files.extend(path for path in Path(directory).rglob("*") if path.is_file())
    result = {}
    for path in files:
        try:
            metadata = path.stat()
            result[path] = (metadata.st_size, metadata.st_mtime_ns)
        except FileNotFoundError:
            pass
    return result

previous = None
try:
    while True:
        current = snapshot()
        if current != previous:
            previous = current
            subprocess.run(["./scripts/push-mobile-scene.sh", *sys.argv[1:]])
        time.sleep(0.25)
except KeyboardInterrupt:
    pass
PY
fi

app=local.factory.ffcrate.storybook
revision=$(python3 -c 'import time; print(time.time_ns())')
case "$variant" in
    ios)
        container=$(xcrun simctl get_app_container "$device" "$app" data)
        module=$(./scripts/build-mobile-storybook.sh ios scene)
        directory="$container/tmp/ffcrate-live"
        mkdir -p "$directory"
        temporary="$directory/.incoming-$revision"
        cp "$module" "$temporary"
        mv "$temporary" "$directory/scene-$revision.dylib"
        ;;
    android)
        sdk=${ANDROID_SDK_ROOT:-${ANDROID_HOME:-"$HOME/Library/Android/sdk"}}
        adb="$sdk/platform-tools/adb"
        directory=cache/ffcrate-live
        temporary="$directory/.incoming-$revision"
        "$adb" -s "$device" shell run-as "$app" mkdir -p "$directory"
        module=$(./scripts/build-mobile-storybook.sh android scene)
        "$adb" -s "$device" shell -T "run-as $app sh -c 'cat >$temporary'" < "$module"
        "$adb" -s "$device" shell run-as "$app" chmod 400 "$temporary"
        "$adb" -s "$device" shell run-as "$app" mv "$temporary" "$directory/scene-$revision.so"
        ;;
esac
