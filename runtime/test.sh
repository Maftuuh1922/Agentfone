#!/bin/bash
set -eu
cd "$(dirname "$0")"
t=$(mktemp -d "${TMPDIR%/}/probe.XXXXXXXX")
trap 'rm -rf "$t"' EXIT
sed 's/Hello from API 37/A second greeting/' Main.java > "$t/Main.java"
bash fixture.sh "$t/Main.java"
mv target/hello.apk target/other.apk
sed 's/setContentView(view);/finish();/' Main.java > "$t/Main.java"
bash fixture.sh "$t/Main.java"
mv target/hello.apk target/negative.apk
bash xml.sh
bash xml.sh gestures gestures.apk
bash xml.sh crash crash.apk
bash xml.sh swap-a swap-a.apk
bash xml.sh swap-b swap-b.apk
bash multidex.sh
bash fixture.sh
cargo test --locked
bash radio.sh
