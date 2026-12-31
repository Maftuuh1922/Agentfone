#!/bin/bash
set -eu
cd "$(dirname "$0")"
bt="$ANDROID_HOME/build-tools/37.0.0"
api="$ANDROID_HOME/platforms/android-37.0/android.jar"
out=$(mktemp -d "${TMPDIR%/}/xml.XXXXXXXX")
trap 'rm -rf "$out"' EXIT
cp -R ui/res "$out/res"
mkdir -p "$out/res/drawable" "$out/classes" target
python3 - "$out/res/drawable/mark.png" <<'PY'
import struct, sys, zlib
pack=lambda n: struct.pack('>I',n)
def chunk(name,data):return pack(len(data))+name+data+pack(zlib.crc32(name+data))
rows=b''.join(b'\0'+b''.join(bytes((25,104,120) if x==y or x+y==7 else (220,236,237)) for x in range(8)) for y in range(8))
open(sys.argv[1],'wb').write(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',pack(8)+pack(8)+bytes((8,2,0,0,0)))+chunk(b'IDAT',zlib.compress(rows))+chunk(b'IEND',b''))
PY
"$bt/aapt2" compile --dir "$out/res" -o "$out/res.zip"
"$bt/aapt2" link -I "$api" --manifest AndroidManifest.xml --java "$out" -o "$out/ui.apk" "$out/res.zip"
javac --release 8 -classpath "$api" -d "$out/classes" ui/Main.java "$out/dev/lab/hello/R.java"
"$bt/d8" --min-api 26 --lib "$api" --output "$out" "$out/classes/dev/lab/hello/"*.class
(cd "$out" && zip -0q ui.apk classes.dex)
cp "$out/ui.apk" target/ui.apk
