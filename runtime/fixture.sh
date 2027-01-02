#!/bin/bash
set -eu
cd "$(dirname "$0")"
bt="$ANDROID_HOME/build-tools/37.0.0"
api="$ANDROID_HOME/platforms/android-37.0/android.jar"
out=$(mktemp -d "${TMPDIR%/}/fixture.XXXXXXXX")
trap 'rm -rf "$out"' EXIT
javac --release 8 -classpath "$api" -d "$out" "${1:-Main.java}"
"$bt/d8" --min-api 26 --lib "$api" --output "$out" "$out/dev/lab/hello/Main.class"
"$bt/aapt2" link -I "$api" --manifest AndroidManifest.xml -o "$out/app.apk"
(cd "$out" && zip -0q app.apk classes.dex)
mkdir -p target
cp "$out/app.apk" target/hello.apk
