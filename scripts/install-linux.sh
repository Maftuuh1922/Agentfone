#!/bin/sh
# Install Gawai host tools on Linux. Does not download guest media.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
prefix=${PREFIX:-"$HOME/.local"}
need() { command -v "$1" >/dev/null 2>&1 || { echo "missing $1" >&2; exit 2; }; }
need cargo
if [ "$(uname -m)" = aarch64 ] || [ "$(uname -m)" = arm64 ]; then
  need qemu-system-aarch64
else
  need qemu-system-x86_64
fi
need qemu-img
cargo build --release -p gawai-host -p gawai-apk --manifest-path "$root/Cargo.toml"
install -d "$prefix/bin"
install -m 0755 "$root/target/release/gawai" "$prefix/bin/gawai"
install -m 0755 "$root/target/release/gawai-apk" "$prefix/bin/gawai-apk"
echo "installed $prefix/bin/gawai"
echo "If /dev/kvm is missing, gawai will warn and use QEMU TCG."
if [ "$(uname -m)" = aarch64 ] || [ "$(uname -m)" = arm64 ]; then
  echo "Fetch media with: GW_MEDIA_ROOT=... python3 $root/native/lineage24/prepare_arm64.py --download"
else
  echo "Fetch media with: GW_MEDIA_ROOT=... python3 $root/native/lineage24/prepare_virtio_x86.py --download"
fi
echo "Headless smoke: $root/scripts/smoke.sh"
