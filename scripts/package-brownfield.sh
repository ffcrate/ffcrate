#!/bin/sh
set -eu

case "${1:-}" in
    ios)
        if [ "$#" -ne 5 ]; then
            echo 'Usage: package-brownfield.sh ios device.a simulator.a headers output.xcframework' >&2
            exit 2
        fi
        [ -f "$2" ] && [ -f "$3" ] && [ -d "$4" ] && [ ! -e "$5" ]
        xcodebuild -create-xcframework -library "$2" -headers "$4" -library "$3" -headers "$4" -output "$5"
        ;;
    android)
        if [ "$#" -ne 6 ]; then
            echo 'Usage: package-brownfield.sh android AndroidManifest.xml classes.jar ABI scene.so output.aar' >&2
            exit 2
        fi
        case "$4" in
            arm64-v8a|x86_64) ;;
            *) echo 'Unsupported Android ABI' >&2; exit 2 ;;
        esac
        [ -f "$2" ] && [ -f "$3" ] && [ -f "$5" ] && [ ! -e "$6" ]
        case "$6" in /*) output="$6" ;; *) output="$PWD/$6" ;; esac
        stage=$(mktemp -d)
        trap 'rm -rf "$stage"' EXIT HUP INT TERM
        mkdir -p "$stage/jni/$4"
        cp "$2" "$stage/AndroidManifest.xml"
        cp "$3" "$stage/classes.jar"
        cp "$5" "$stage/jni/$4/$(basename "$5")"
        (cd "$stage" && zip -q -r "$output" AndroidManifest.xml classes.jar jni)
        ;;
    *)
        echo 'Usage: package-brownfield.sh ios|android …' >&2
        exit 2
        ;;
esac
