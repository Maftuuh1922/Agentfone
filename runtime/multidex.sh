#!/bin/bash
# Two dex files: Main lives in classes.dex and calls Helper in classes2.dex.
set -eu
cd "$(dirname "$0")"
bt="$ANDROID_HOME/build-tools/37.0.0"
api="$ANDROID_HOME/platforms/android-37.0/android.jar"
out=$(mktemp -d "${TMPDIR%/}/multidex.XXXXXXXX")
trap 'rm -rf "$out"' EXIT
mkdir -p "$out/main" "$out/helper" target
"$bt/aapt2" compile --dir multidex/res -o "$out/res.zip"
"$bt/aapt2" link -I "$api" --manifest multidex/AndroidManifest.xml --java "$out" -o "$out/app.apk" "$out/res.zip"
test -f "$out/dev/lab/multidex/R.java"
javac --release 8 -d "$out/helper" multidex/Helper.java
javac --release 8 -classpath "$api:$out/helper" -d "$out/main" multidex/Main.java "$out/dev/lab/multidex/R.java"
"$bt/d8" --min-api 26 --lib "$api" --output "$out/main" "$out/main/dev/lab/multidex/Main.class" "$out/main/dev/lab/multidex/R.class"
"$bt/d8" --min-api 26 --output "$out/helper" "$out/helper/dev/lab/multidex/Helper.class"
cp "$out/main/classes.dex" "$out/classes.dex"
cp "$out/helper/classes.dex" "$out/classes2.dex"
(cd "$out" && zip -0q app.apk classes.dex classes2.dex)
cp "$out/app.apk" target/multidex.apk
