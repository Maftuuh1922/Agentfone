#!/bin/sh
set -eu
cd "$(dirname "$0")"
[ "$(uname -sm)" = 'Darwin x86_64' ] || exit 1
export SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
"${RUSTC:-rustc}" --edition=2021 --test main.rs -o probe
codesign -s - --force --entitlements hypervisor.plist ./probe
codesign --verify --strict ./probe
exec ./probe --test-threads=1 --nocapture
