#!/bin/bash
set -eu
umask 077
cd "$(dirname "$0")"
export JAVA_HOME="${JAVA_HOME:-$HOME/Library/Android/runtime/jdk21/Contents/Home}"
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
export PATH="$JAVA_HOME/bin:$sdk/build-tools/35.0.0:$PATH"
api="$sdk/platforms/android-35/android.jar"
mkdir -p out
w=$(mktemp -d "$HERMES_HOME/cache/scratch/gps.XXXXXXXX")
javac --release 11 -d "$w" Route.java RouteTest.java
java -ea -cp "$w" dev.gawai.gps.RouteTest
javac --release 11 -classpath "$api" -d "$w" Main.java Route.java
d8 --lib "$api" --min-api 31 --output "$w" "$w/dev/gawai/gps/Main.class" "$w/dev/gawai/gps/Route.class"
aapt2 link -I "$api" --manifest AndroidManifest.xml -o "$w/unsigned.apk"
(cd "$w"; zip -q -0 unsigned.apk classes.dex)
zipalign -f 4 "$w/unsigned.apk" "$w/aligned.apk"
export GW_TEST_PASS=$(openssl rand -hex 16)
keytool -genkeypair -alias test -keyalg RSA -keysize 2048 -keystore "$w/local.p12" -storepass:env GW_TEST_PASS -validity 90 -dname CN=GawaiTest >/dev/null
apksigner sign --ks "$w/local.p12" --ks-pass env:GW_TEST_PASS --out out/Gawai-GPS-Test.apk "$w/aligned.apk"
apksigner verify --verbose out/Gawai-GPS-Test.apk
aapt2 dump badging out/Gawai-GPS-Test.apk | awk '/^(package:|launchable-activity:|uses-permission:)/'
