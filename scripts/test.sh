#!/bin/sh
# Portable Gawai checks. Safe to run on Linux or macOS. Does not boot Android.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$root"

(
  cd scripts
  python3 -B -m unittest test_lineage_metrics test_measure test_gps_session test_prepare_virtio_x86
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
fi

cargo test --manifest-path "$root/Cargo.toml" --workspace

echo "Portable Gawai tests passed"
