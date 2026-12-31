#!/bin/bash
set -eu
umask 077
cd "$(dirname "$0")"
export JAVA_HOME="${JAVA_HOME:-$HOME/Library/Android/runtime/jdk21/Contents/Home}"
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
export PATH="$JAVA_HOME/bin:$sdk/build-tools/35.0.0:$PATH"
api="$sdk/platforms/android-35/android.jar"
export TMPDIR="${HERMES_HOME:?}/cache/scratch/"
w=$(mktemp -d "${TMPDIR}gpsmon.XXXXXXXX")
trap 'rm -f "$w/local.p12"' EXIT
mkdir -p out "$w/test" "$w/classes"
javac --release 11 -d "$w/test" FixGate.java FixGateTest.java
java -ea -cp "$w/test" dev.gawai.receiver.FixGateTest
javac --release 11 -classpath "$api" -d "$w/classes" Main.java FixGate.java
d8 --lib "$api" --min-api 31 --output "$w" "$w/classes/dev/gawai/receiver/"*.class
aapt2 link -I "$api" --manifest AndroidManifest.xml -o "$w/unsigned.apk"
(cd "$w"; zip -q -0 unsigned.apk classes.dex)
zipalign -f 4 "$w/unsigned.apk" "$w/aligned.apk"
pass=$(openssl rand -hex 16)
export pass
keytool -genkeypair -alias monitor -keyalg RSA -keysize 2048 -keystore "$w/local.p12" -storepass:env pass -validity 90 -dname CN=GawaiMonitor
apksigner sign --ks "$w/local.p12" --ks-pass env:pass --out "$w/monitor.apk" "$w/aligned.apk"
unset pass
apksigner verify --verbose "$w/monitor.apk"
zipalign -c 4 "$w/monitor.apk"
python3 -B check_apk.py "$w/monitor.apk"
dest=out/Gawai-GPS-Monitor.apk
if [[ -e "$dest" ]]; then dest="$w/monitor.apk"; else mv "$w/monitor.apk" "$dest"; fi
shasum -a 256 "$dest"
