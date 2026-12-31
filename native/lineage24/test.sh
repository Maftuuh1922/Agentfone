#!/bin/sh
set -eu
cd "$(dirname "$0")"
sh build.sh
runner="$HOME/Library/Application Support/Gawai/native/lineage24/trial"
codesign --verify --strict "$runner"
for arg in --install --console --timeout=0; do
  result=0
  "$runner" "$arg" || result=$?
  test "$result" = 64
done
"$runner" --check
