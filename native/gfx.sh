#!/bin/sh
set -eu
cd "$(dirname "$0")"
lib="$HOME/Library/Android/sdk/emulator/lib64"
d=$(mktemp -d)
trap 'rm -f "$d/gfx"; rmdir "$d"' EXIT
"$HOME/.cargo/bin/rustc" --edition=2021 gfx.rs -L "native=$lib" -C "link-arg=-Wl,-rpath,$lib" -C "link-arg=-Wl,-rpath,$lib/gles_angle" -C "link-arg=-Wl,-rpath,$lib/vulkan" -o "$d/gfx"
"$d/gfx"
