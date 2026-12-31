#!/bin/sh
set -eu
cd "$(dirname "$0")"
[ "$(uname -sm)" = 'Darwin x86_64' ] || exit 1
export SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
d=$(mktemp -d)
trap 'rm -f "$d/boot"; rmdir "$d"' EXIT
"${RUSTC:-rustc}" --edition=2021 --test boot.rs -o "$d/boot"
codesign -s - --force --entitlements hypervisor.plist "$d/boot"
codesign --verify --strict "$d/boot"
"$d/boot" --test-threads=1 --nocapture "$@"
