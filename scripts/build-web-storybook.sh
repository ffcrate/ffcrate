#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
output=${1:-target/storybook-web}
base=${2:-/}
target=wasm32-unknown-unknown
build_dir=${FFCRATE_WEB_TARGET_DIR:-target/web-toolchain}
profile=${FFCRATE_WEB_PROFILE:-release}
export_profile=${FFCRATE_WEB_EXPORT_PROFILE:-$profile}
cargo_bin=${FFCRATE_DEV_CARGO:-cargo}
set -- -p ffcrate-web-storybook
if [ "$profile" = web-dev ] && [ "${FFCRATE_WEB_AGENT:-0}" = 1 ]; then
    set -- "$@" --features agent
fi
if [ "${FFCRATE_WEB_WEBRTC:-0}" = 1 ]; then
    set -- "$@" --features webrtc
fi
sh ./scripts/build-wasm.sh "$@" --lib
sh ./scripts/build-wasm.sh -p ffcrate-preview --features gallery --lib
"$cargo_bin" run --locked --offline --profile "$export_profile" "$@" -- export \
    "$output" "$build_dir/$target/$profile/ffcrate_web_storybook.wasm" "$base"
