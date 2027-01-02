#!/bin/bash
set -euo pipefail
umask 077
cd "$(dirname "$0")"
mkdir -p out
out=$(cd out && pwd)
export TMPDIR="$out" JAVA_HOME="${JAVA_HOME:-$HOME/Library/Android/runtime/jdk21/Contents/Home}"
sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
export PATH="$JAVA_HOME/bin:$sdk/build-tools/35.0.0:$PATH"
api="$sdk/platforms/android-35/android.jar"
w=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf "$w"' EXIT
javac -version
aapt2 version
javac --release 11 -d "$w/test" Model.java ModelTest.java
java -ea -cp "$w/test" dev.agentfone.home.ModelTest
javac --release 11 -classpath "$api" -d "$w/app" Main.java Model.java
d8 --lib "$api" --min-api 31 --output "$w" "$w"/app/dev/agentfone/home/*.class
aapt2 link -I "$api" --manifest AndroidManifest.xml -o "$w/base.apk"
(cd "$w"; zip -q -0 base.apk classes.dex)
zipalign -f 4 "$w/base.apk" "$w/aligned.apk"
export LAB_PASS=$(openssl rand -hex 24)
keytool -genkeypair -alias lab -keyalg RSA -keysize 2048 -keystore "$w/lab.p12" -storepass:env LAB_PASS -validity 30 -dname CN=AgentfoneHomeLab
apk="$w/AgentfoneHome.apk"
apksigner sign --v1-signing-enabled false --v4-signing-enabled false --ks "$w/lab.p12" --ks-pass env:LAB_PASS --out "$apk" "$w/aligned.apk"
unset LAB_PASS
apksigner verify --verbose --print-certs "$apk"
zipalign -c -v 4 "$apk"
aapt2 dump xmltree "$apk" --file AndroidManifest.xml > "$out/manifest.txt"
aapt2 dump badging "$apk" > "$out/badging.txt"
python3 -B - "$out" "$apk" <<'PY'
import sys,zipfile,pathlib,re
out=pathlib.Path(sys.argv[1]); b=(out/'badging.txt').read_text(); m=(out/'manifest.txt').read_text()
assert "package: name='dev.agentfone.home'" in b and "launchable-activity: name='dev.agentfone.home.Main'" in b
assert re.findall(r"uses-permission: name='([^']+)'",b)==['android.permission.REQUEST_DELETE_PACKAGES']
filters=m.split('E: intent-filter')[1:]; assert len(filters)==2
for f,cat in zip(filters,['HOME','LAUNCHER']): assert 'android.intent.action.MAIN' in f and 'android.intent.category.'+cat in f
assert 'android.intent.category.DEFAULT' in filters[0]
with zipfile.ZipFile(sys.argv[2]) as z:
 assert z.testzip() is None and set(z.namelist())=={'AndroidManifest.xml','resources.arsc','classes.dex'}
 dex=z.read('classes.dex'); assert b'Ldev/agentfone/home/Main;' in dex and b'ModelTest' not in dex
print('PASS manifest HOME+DEFAULT / LAUNCHER, permission allowlist, DEX & ZIP contents')
PY
mv "$apk" "$out/AgentfoneHome.apk"
shasum -a 256 "$out/AgentfoneHome.apk"
