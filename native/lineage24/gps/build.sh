#!/bin/bash
set -eu
umask 077
cd "$(dirname "$0")"
if [ -z "${JAVA_HOME:-}" ]; then
  if [ -d "$HOME/Library/Android/runtime/jdk21/Contents/Home" ]; then
    JAVA_HOME="$HOME/Library/Android/runtime/jdk21/Contents/Home"
  elif command -v javac >/dev/null 2>&1; then
    JAVA_HOME=$(dirname "$(dirname "$(command -v javac)")")
  fi
fi
export JAVA_HOME
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"
export PATH="$JAVA_HOME/bin:$sdk/build-tools/35.0.0:$PATH"
api="$sdk/platforms/android-35/android.jar"
if [ ! -f "$api" ]; then
  echo "Android SDK platform 35 not found. Set ANDROID_HOME." >&2
  exit 2
fi
mkdir -p out
scratch=${TMPDIR:-/tmp}
w=$(mktemp -d "$scratch/gps.XXXXXXXX")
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
