#!/bin/bash
set -eu
cd "$(dirname "$0")"
src=${1:-ui}
apk=${2:-ui.apk}
if [ "$src" = ui ]; then
    manifest=AndroidManifest.xml
else
    manifest=$src/AndroidManifest.xml
fi
bt="$ANDROID_HOME/build-tools/37.0.0"
api="$ANDROID_HOME/platforms/android-37.0/android.jar"
tmp="${TMPDIR:-${RUNNER_TEMP:-/tmp}}"
out=$(mktemp -d "${tmp%/}/xml.XXXXXXXX")
trap 'rm -rf "$out"' EXIT
cp -R "$src/res" "$out/res"
mkdir -p "$out/res/drawable" "$out/classes" target
python3 - "$out/res/drawable/mark.png" <<'PY'
import struct, sys, zlib
pack=lambda n: struct.pack('>I',n)
def chunk(name,data):return pack(len(data))+name+data+pack(zlib.crc32(name+data))
rows=b''.join(b'\0'+b''.join(bytes((25,104,120) if x==y or x+y==7 else (220,236,237)) for x in range(8)) for y in range(8))
open(sys.argv[1],'wb').write(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',pack(8)+pack(8)+bytes((8,2,0,0,0)))+chunk(b'IDAT',zlib.compress(rows))+chunk(b'IEND',b''))
PY
"$bt/aapt2" compile --dir "$out/res" -o "$out/res.zip"
"$bt/aapt2" link -I "$api" --manifest "$manifest" --java "$out" -o "$out/ui.apk" "$out/res.zip"
pkg=$(sed -n 's/.*package="\([^"]*\)".*/\1/p' "$manifest")
dir=$(printf '%s' "$pkg" | tr . /)
javac --release 8 -classpath "$api" -d "$out/classes" "$src/Main.java" "$out/$dir/R.java"
"$bt/d8" --min-api 26 --lib "$api" --output "$out" "$out/classes/$dir/"*.class
(cd "$out" && zip -0q ui.apk classes.dex)
cp "$out/ui.apk" "target/$apk"
