#!/bin/sh
# Android NativeActivity is packaged from the library target.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"
"${PYTHON:-python3}" tools/build_assets.py target/android-assets
if [ "${1:-}" = --profile-apk ]; then
    shift
    exec "${PYTHON:-python3}" tools/build_android_profile.py "$@"
fi
cargo apk build --lib --target aarch64-linux-android "$@"
