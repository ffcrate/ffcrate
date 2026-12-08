#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
output=${1:-target/docs-site}
./scripts/build-web-storybook.sh "$output/playground" /playground/
preview_wasm=${FFCRATE_WEB_TARGET_DIR:-target/web-toolchain}/wasm32-unknown-unknown/${FFCRATE_WEB_PROFILE:-release}/ffcrate_preview.wasm
rustdoc_target=${FFCRATE_RUSTDOC_TARGET_DIR:-target/docs-rustdoc}
cargo doc --locked --offline --workspace --all-features --no-deps --target-dir "$rustdoc_target"
PYTHONDONTWRITEBYTECODE=1 python3 apps/docs-site/build.py "$output" --rustdoc "$rustdoc_target/doc" --preview-wasm "$preview_wasm"
