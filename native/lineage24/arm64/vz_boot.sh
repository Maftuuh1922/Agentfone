#!/bin/sh
# Build and optionally run the Apple Silicon VZ ARM64 helper.
# Does not replace the Intel Phone UI in preview.m.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/../../.." && pwd)
out=${GW_VZ_ARM64_BIN:-"$root/run-vz-arm64/gawai-vz-arm64"}
mkdir -p "$(dirname "$out")"
if [ "$(uname -s)" != Darwin ]; then
  echo "vz_boot.sh compiles only on macOS" >&2
  exit 2
fi
clang -O2 -fobjc-arc -Wall -Wextra -Werror \
  -framework Foundation -framework Virtualization \
  "$root/native/lineage24/arm64/vz_boot.m" -o "$out"
codesign -s - --entitlements "$root/native/lineage24/vz.plist" "$out"
if [ "${1:-}" = "--check" ] || [ "${1:-}" = "--build-only" ]; then
  if [ "${1:-}" = "--check" ]; then
    "$out" --check
  fi
  exit 0
fi
exec "$out" "$@"
