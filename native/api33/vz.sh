#!/bin/sh
set -eu
cd "$(dirname "$0")"
d=$(mktemp -d "$PWD/.boot.XXXXXXXX")
trap 'rm -f "$d/vz" "$d/data.img" "$d/metadata.img"; rmdir "$d"' EXIT
export GW_DATA="$d/data.img"
mkfile -n 4g "$GW_DATA"
pt="$HOME/Library/Android/sdk/platform-tools"
MKE2FS_CONFIG="$pt/mke2fs.conf" "$pt/mke2fs" -q -t ext4 -b 4096 -O encrypt,quota,verity -L data "$GW_DATA"
export GW_META="$d/metadata.img"
cp "$HOME/Library/Android/sdk/system-images/android-33/google_apis_playstore/x86_64/encryptionkey.img" "$GW_META"
bin="$d/vz"
xcrun clang -fobjc-arc -fblocks -framework Foundation -framework Virtualization vz.m -o "$bin"
codesign -s - --force --entitlements vz.plist "$bin"
codesign --verify --strict "$bin"
"$bin"
