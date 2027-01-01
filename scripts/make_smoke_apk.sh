#!/bin/sh
# Build a tiny signed APK used only by the headless smoke test.
set -eu
out=${1:-}
if [ -z "$out" ]; then
  echo "usage: make_smoke_apk.sh OUT.apk" >&2
  exit 64
fi
need() { command -v "$1" >/dev/null 2>&1 || { echo "missing $1" >&2; exit 2; }; }
need python3
# GitHub's Android setup installs build-tools under the SDK and leaves them off PATH.
for sdk in "${ANDROID_HOME:-}" "${ANDROID_SDK_ROOT:-}"; do
  [ -d "$sdk/build-tools" ] || continue
  newest=$(python3 - "$sdk/build-tools" <<'PY'
import pathlib, sys
root = pathlib.Path(sys.argv[1])
def key(path):
    parts = []
    for bit in path.name.split("."):
        parts.append(int(bit) if bit.isdigit() else 0)
    return parts
dirs = [path for path in root.iterdir() if path.is_dir()]
if dirs:
    print(max(dirs, key=key))
PY
)
  if [ -n "$newest" ]; then
    PATH="$newest:$PATH"
  fi
done
export PATH
need apksigner
need zipalign
need keytool
work=$(mktemp -d "${TMPDIR:-/tmp}/gawai-smoke-apk.XXXXXX")
trap 'rm -rf "$work"' EXIT

android_jar=""
for candidate in \
  "${ANDROID_HOME:-}/platforms/android-35/android.jar" \
  "${ANDROID_SDK_ROOT:-}/platforms/android-35/android.jar" \
  "$HOME/Android/Sdk/platforms/android-35/android.jar" \
  "$HOME/Library/Android/sdk/platforms/android-35/android.jar" \
  /usr/lib/android-sdk/platforms/android-23/android.jar
do
  if [ -f "$candidate" ]; then android_jar=$candidate; break; fi
done
if [ -z "$android_jar" ]; then
  mkdir -p "$work/sdk"
  python3 - "$work/sdk" <<'PY'
import pathlib, sys, urllib.request, zipfile
dest = pathlib.Path(sys.argv[1])
# Distro aapt is too old for the API 35 resource table. API 28 is enough
# to compile a manifest-only smoke APK that Android 17 can still install.
url = "https://dl.google.com/android/repository/platform-28_r06.zip"
zip_path = dest / "platform-28.zip"
urllib.request.urlretrieve(url, zip_path)
with zipfile.ZipFile(zip_path) as archive:
    archive.extract("android-9/android.jar", dest)
print(dest / "android-9/android.jar")
PY
  android_jar="$work/sdk/android-9/android.jar"
fi

cat > "$work/AndroidManifest.xml" <<'EOF'
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="dev.gawai.smoke" android:versionCode="1" android:versionName="0.1">
  <uses-sdk android:minSdkVersion="28" android:targetSdkVersion="28"/>
  <application android:label="GawaiSmoke" android:hasCode="false"/>
</manifest>
EOF

if command -v aapt >/dev/null 2>&1; then
  aapt package -M "$work/AndroidManifest.xml" -I "$android_jar" -F "$work/unsigned.apk" >/dev/null
elif command -v aapt2 >/dev/null 2>&1; then
  aapt2 link -I "$android_jar" --manifest "$work/AndroidManifest.xml" -o "$work/unsigned.apk"
else
  echo "missing aapt or aapt2" >&2
  exit 2
fi
zipalign -f 4 "$work/unsigned.apk" "$work/aligned.apk"
pass=$(openssl rand -hex 16)
keytool -genkeypair -alias smoke -keyalg RSA -keysize 2048 -keystore "$work/smoke.p12" \
  -storepass "$pass" -validity 2 -dname CN=GawaiSmoke >/dev/null
apksigner sign --ks "$work/smoke.p12" --ks-pass "pass:$pass" --out "$out" "$work/aligned.apk"
apksigner verify "$out"
echo "wrote $out"
