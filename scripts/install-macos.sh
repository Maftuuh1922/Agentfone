#!/bin/sh
# Build the macOS Phone app and the shared QEMU helper.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
"$root/native/lineage24/enforcing/devfix/preview.sh"
cargo build --release -p gawai-host -p gawai-apk --manifest-path "$root/Cargo.toml"
echo "Mac app: ${GW_PREVIEW_DEST:-$HOME/Applications/Agentfone Phone.app}"
echo "Shared host: $root/target/release/gawai"
