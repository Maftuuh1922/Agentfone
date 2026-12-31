#!/bin/sh
set -eu
cd "$(dirname "$0")"
report=$(mktemp ./fullboot-test.XXXXXX)
trap 'rm -f "$report"' EXIT
python3 -B fullboot.py "$@" > "$report" || { cat "$report"; exit 1; }
cat "$report"
grep -q 'uid=2000(shell)' "$report"
grep -q 'Enforcing' "$report"
grep -q '^PROP:service.adb.tcp.port=' "$report"
grep -q '^NET:link:.*eth0:' "$report"
grep -q '^NET:addr:.*eth0.*inet ' "$report"
grep -q '^NET:listen:.*LISTEN.*:5555 ' "$report"
grep -q '^NET:rule:0:' "$report"
grep -q '^NET:egress:' "$report"
grep -q 'Abort message:' "$report"
grep -q 'graphics.composer@2.3-service' "$report"
grep -q 'surfaceflinger' "$report"
