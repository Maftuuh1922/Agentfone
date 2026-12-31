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
scratch=${TMPDIR:-/tmp}
w=$(mktemp -d "$scratch/gpsdrive.XXXXXXXX")
trap 'rm -f "$w/local.p12"' EXIT
mkdir -p out "$w/test" "$w/classes"
javac --release 11 -d "$w/test" ../Route.java ../RouteTest.java Plan.java PlanTest.java
java -ea -cp "$w/test" dev.gawai.gps.RouteTest
java -ea -cp "$w/test" dev.gawai.gps.PlanTest
javac --release 11 -classpath "$api" -d "$w/classes" Main.java ../Route.java Plan.java Playback.java
d8 --lib "$api" --min-api 34 --output "$w" "$w/classes/dev/gawai/gps/"*.class
aapt2 link -I "$api" --manifest AndroidManifest.xml -o "$w/unsigned.apk"
(cd "$w"; zip -q -0 unsigned.apk classes.dex)
zipalign -f 4 "$w/unsigned.apk" "$w/aligned.apk"
pass=$(openssl rand -hex 16)
export pass
keytool -genkeypair -alias drive -keyalg RSA -keysize 2048 -keystore "$w/local.p12" -storepass:env pass -validity 90 -dname CN=GawaiDrive
apksigner sign --ks "$w/local.p12" --ks-pass env:pass --out "$w/drive.apk" "$w/aligned.apk"
unset pass
apksigner verify --verbose "$w/drive.apk"
zipalign -c 4 "$w/drive.apk"
python3 -B check_apk.py "$w/drive.apk"
dest=out/Gawai-GPS-Drive.apk
if [[ -e "$dest" ]]; then dest="$w/drive.apk"; else mv "$w/drive.apk" "$dest"; fi
if command -v shasum >/dev/null 2>&1; then shasum -a 256 "$dest"; else sha256sum "$dest"; fi
