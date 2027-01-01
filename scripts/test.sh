#!/bin/sh
# Portable Gawai checks. Safe to run on Linux or macOS. Does not boot Android.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$root"

(
  cd scripts
  python3 -B -m unittest test_lineage_metrics test_measure test_gps_session test_mac_host test_prepare_arm64 test_prepare_virtio_x86 test_vm_mcp test_sync_vm_apps
)

(
  cd native/lineage24/enforcing/devfix
  python3 -B -m unittest \
    test_preview test_phone_nodes test_readiness test_trace \
    test_probe_status test_disk test_vz_profile test_phone_image \
    test_apk_disk
)

java_tmp=$(mktemp -d "${TMPDIR:-/tmp}/gawai-java.XXXXXX")
trap 'rm -rf "$java_tmp"' EXIT
javac --release 11 -d "$java_tmp" \
  native/lineage24/gps/Route.java native/lineage24/gps/RouteTest.java
java -ea -cp "$java_tmp" dev.gawai.gps.RouteTest
javac --release 11 -d "$java_tmp" \
  native/lineage24/gps/monitor/FixGate.java native/lineage24/gps/monitor/FixGateTest.java
java -ea -cp "$java_tmp" dev.gawai.receiver.FixGateTest
javac --release 11 -d "$java_tmp" \
  native/lineage24/gps/Route.java native/lineage24/gps/drive/Plan.java \
  native/lineage24/gps/drive/PlanTest.java
java -ea -cp "$java_tmp" dev.gawai.gps.PlanTest

if [ "$(uname -s)" = Darwin ]; then
  echo "macOS host compile/UI tests still need media for --check; UI tests run from preview.sh"
  if command -v clang >/dev/null 2>&1; then
    work=$(mktemp -d "${TMPDIR:-/tmp}/gawai-mac.XXXXXX")
    rustc --edition 2021 -Dwarnings --crate-type staticlib -C opt-level=s -C panic=abort \
      native/lineage24/enforcing/devfix/apk_disk.rs -o "$work/libdrop.a"
    clang -O2 -fobjc-arc -Wall -Wextra -Werror \
      -framework QuartzCore -framework Cocoa -framework Virtualization \
      -framework UniformTypeIdentifiers -framework IOKit -Wl,-dead_strip \
      native/lineage24/enforcing/devfix/test_phone_ui.m "$work/libdrop.a" \
      -o "$work/test-ui"
    "$work/test-ui"
    rm -rf "$work"
  fi
fi

bash "$root/scripts/test_preview_nounset.sh"

cargo test --manifest-path "$root/Cargo.toml" --workspace

echo "Portable Gawai tests passed"
