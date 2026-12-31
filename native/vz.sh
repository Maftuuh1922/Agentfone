#!/bin/sh
set -eu
cd "$(dirname "$0")"
d=$(mktemp -d)
trap 'rm -f "$d/vz" "$d/data.img" "$d/metadata.img"; rmdir "$d"' EXIT
export GW_DATA="$d/data.img"
mkfile -n 4g "$GW_DATA"
pt="$HOME/Library/Android/sdk/platform-tools"
MKE2FS_CONFIG="$pt/mke2fs.conf" "$pt/mke2fs" -q -t ext4 -b 4096 -O encrypt,quota,verity -L data "$GW_DATA"
export GW_META="$d/metadata.img"
cp "$HOME/Library/Android/sdk/system-images/android-30/google_apis/x86_64/encryptionkey.img" "$GW_META"
if [ "$#" -eq 1 ]; then
    bin="$1"
else
    bin="$d/vz"
live_flags=
if [ "${GW_DISPLAY:-}" = 1 ]; then
    [ -z "${GW_NAT_IMAGE:-}${GW_LIVE:-}" ] || exit 2
    live_flags='-DGW_DISPLAY -framework AppKit'
fi
if [ -n "${GW_LIVE:-}" ]; then live_flags='-DGW_LIVE -framework AppKit -lz'; fi
xcrun clang -fobjc-arc -fblocks -framework Foundation -framework Virtualization $live_flags vz.m -o "$d/vz"
codesign -s - --force --entitlements vz.plist "$d/vz"
fi
codesign --verify --strict "$bin"
"$bin"
