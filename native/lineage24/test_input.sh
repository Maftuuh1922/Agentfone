#!/bin/sh
set -eu
cd "$(dirname "$0")"
w="$HOME/Library/Application Support/Gawai/native/lineage24"
out=$("$w/trial" --lab-check 2>&1)
printf '%s\n' "$out" | grep -F '2304 MiB; touch bridge'
t=$(mktemp -d "$TMPDIR/gw-input.XXXXXXXX")
clang -fobjc-arc -framework Cocoa test_touch.m -o "$t/check"
"$t/check"
