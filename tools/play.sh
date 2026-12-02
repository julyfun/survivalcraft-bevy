#!/bin/sh
# Native macOS/Linux development entry; optional local caches stay untracked.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"
if [ -f target/macos/build-env.sh ]; then
    . ./target/macos/build-env.sh
fi
export PATH="$HOME/.cargo/bin:$PATH"
for size in 12 18 24 32; do
    if [ ! -f "assets/imported/Fonts/Pericles$size.ttf" ]; then
        "${PYTHON:-python3}" tools/import_native_fonts.py
        break
    fi
done
jobs=${CARGO_BUILD_JOBS:-4}
cargo build --locked --features dev --target-dir target/dev -j "$jobs"
binary="$root/target/dev/debug/survivalcraft-bevy"
libraries="$root/target/dev/debug/deps:$(rustc --print target-libdir)"
case $(uname -s) in
    Darwin)
        export DYLD_LIBRARY_PATH="$libraries${DYLD_LIBRARY_PATH:+:$DYLD_LIBRARY_PATH}"
        default_data="$HOME/Library/Application Support/SurvivalcraftBevy/manual-home"
        hash_file() { shasum -a 256 "$1" | cut -d ' ' -f1; }
        ;;
    Linux)
        export LD_LIBRARY_PATH="$libraries${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
        default_data="${XDG_DATA_HOME:-$HOME/.local/share}/SurvivalcraftBevy/manual-home"
        hash_file() { sha256sum "$1" | cut -d ' ' -f1; }
        ;;
    *) printf '%s\n' 'Use tools/play.ps1 on Windows.' >&2; exit 1 ;;
esac
hash=$(hash_file "$binary")
running="$root/target/dev/debug/survivalcraft-bevy-play-$(printf '%s' "$hash" | cut -c1-16)"
if [ ! -f "$running" ]; then cp -p "$binary" "$running"; fi
if [ "$(hash_file "$running")" != "$hash" ]; then
    printf '%s\n' 'Development launch copy hash mismatch.' >&2
    exit 1
fi
exec "$running" --locale zh-CN --save-dir "${SC_SAVE_DIR:-$default_data}" "$@"
