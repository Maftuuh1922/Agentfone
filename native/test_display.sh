#!/bin/sh
set -eu
cd "$(dirname "$0")"
log=$(mktemp)
trap 'rm -f "$log"' EXIT
GW_DISPLAY=1 sh vz.sh > "$log" 2>&1 || { tail -15 "$log"; exit 1; }
grep -F 'GW-DISPLAY attached' "$log"
grep -F 'init second stage started' "$log"
grep -F 'GW-DISPLAY closed' "$log"
if grep -q "Service 'vendor.hwcomposer.*received signal" "$log"; then printf 'Android compositor failed; no launcher verified.\n'; fi
