#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
target=wasm32-unknown-unknown
build_dir=${FFCRATE_WEB_TARGET_DIR:-target/web-toolchain}
profile=${FFCRATE_WEB_PROFILE:-release}
cargo_bin=${FFCRATE_DEV_CARGO:-cargo}
case "$profile" in
    release|web-dev) ;;
    *) printf '%s\n' 'FFCRATE_WEB_PROFILE must be release or web-dev.' >&2; exit 2 ;;
esac
sysroot=$(rustc --print sysroot)
vendor="$sysroot/lib/rustlib/src/rust/library/vendor"
for library in "$(rustc --print target-libdir --target "$target")"/libstd-*.rlib; do
    if [ -f "$library" ]; then
        exec "$cargo_bin" build --locked --offline --target-dir "$build_dir" --profile "$profile" --target "$target" "$@"
    fi
done

if [ -d "$vendor" ]; then
    # Homebrew can build the target from its own vendored Rust sysroot.
    RUSTC_BOOTSTRAP=1 exec "$cargo_bin" -Z build-std=std,panic_abort \
        --config 'source.crates-io.replace-with="ffcrate-rust-sysroot"' \
        --config "source.ffcrate-rust-sysroot.directory=\"$vendor\"" \
        build --locked --offline --target-dir "$build_dir" --profile "$profile" --target "$target" "$@"
fi

printf '%s\n' 'Install the Rust wasm32-unknown-unknown target before building.' >&2
exit 1
