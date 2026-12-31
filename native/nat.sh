#!/bin/sh
set -eu
cd "$(dirname "$0")"
d=$(mktemp -d)
trap 'rm -f "$d/natprobe" "$d/boot.img" "$d/log"; rmdir "$d"' EXIT
sdk="$HOME/Library/Android/sdk"
set -- "$sdk"/ndk/*/toolchains/llvm/prebuilt/darwin-x86_64/bin/x86_64-linux-android30-clang
"$1" -static -Os -Wall natprobe.c -o "$d/natprobe"
export GW_NAT_IMAGE="$d/boot.img"
gzip -dc "$sdk/system-images/android-30/google_apis/x86_64/ramdisk.img" > "$GW_NAT_IMAGE"
(cd "$d"; printf 'natprobe\n' | cpio -o -H newc >> boot.img)
sh vz.sh > "$d/log" 2>&1 || { tail -10 "$d/log"; exit 1; }
grep -E 'GW-NAT|Kernel panic|Failed to execute|hvc0:|virtio_net ' "$d/log" | cut -c1-160 || true
grep -q 'GW-NAT TCP OK' "$d/log"
