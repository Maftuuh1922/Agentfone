#!/bin/bash
set -eu
umask 077
export TMPDIR="${HERMES_HOME:?}/cache/scratch/"
cd "$(dirname "$0")"
app="${GW_PREVIEW_DEST:-$HOME/Applications/Gawai Phone.app}"
cache="$HOME/Library/Application Support/Gawai/native/lineage24/preview5"
[ ! -e "$app" ] || exit 4
python3 -B -m unittest test_apk_disk test_phone_nodes test_phone_image test_vz_profile test_preview test_readiness test_mesa_disk test_probe_status test_trace test_ro test_disk
if [ ! -e "$cache" ]; then
 GW_EGL=mesa python3 -B - "$cache" <<'PY'
from pathlib import Path
import sys,os,tempfile
from disk_probe import disk
from mesa_disk import prepare_images
root=Path.cwd();dest=Path(sys.argv[1])
with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
    os.chdir(tmp);disk()
    prepare_images()
    dest.mkdir(mode=0o700)
    for name in ['driver.img','mesa.img','blank.img']:
        p=Path(name);p.chmod(0o400);p.rename(dest/('seed.img' if name=='blank.img' else name))
    os.chdir(root)
PY
fi
python3 -B phone_image.py
python3 -B vz_profile.py
w=$(mktemp -d "$HERMES_HOME/cache/scratch/preview.XXXXXXXX")
b="$w/Gawai Phone.app"
mkdir -p "$b/Contents/MacOS"
bin="$b/Contents/MacOS/GawaiPreview"
mkdir -p "$b/Contents/Resources"
cp ../../gps/out/Gawai-GPS-Test.apk ../../gps/monitor/out/Gawai-GPS-Monitor.apk ../../gps/drive/out/Gawai-GPS-Drive.apk "$b/Contents/Resources/"
"$HOME/.cargo/bin/rustc" --edition 2021 -Dwarnings --crate-type staticlib -C opt-level=s -C panic=abort apk_disk.rs -o "$w/libdrop.a"
clang -O2 -arch x86_64 -fobjc-arc -Wall -Wextra -Werror -framework QuartzCore -framework Cocoa -framework Virtualization -framework UniformTypeIdentifiers -Wl,-dead_strip preview.m "$w/libdrop.a" -o "$bin"
printf %s abcdefgh > "$w/input"
clang -O2 -arch x86_64 -fobjc-arc -Wall -Wextra -Werror -framework QuartzCore -framework Cocoa -framework Virtualization -framework UniformTypeIdentifiers -Wl,-dead_strip test_media.m "$w/libdrop.a" -o "$w/test-media"
"$w/test-media" "$w/input"
clang -O2 -arch x86_64 -fobjc-arc -Wall -Wextra -Werror -framework QuartzCore -framework Cocoa -framework Virtualization -framework UniformTypeIdentifiers -Wl,-dead_strip test_phone_ui.m "$w/libdrop.a" -o "$w/test-ui"
"$w/test-ui"
p="$b/Contents/Info.plist"
plutil -create xml1 "$p"
plutil -insert CFBundleName -string 'Gawai Phone' "$p"
plutil -insert CFBundleExecutable -string GawaiPreview "$p"
plutil -insert CFBundleIdentifier -string local.gawai.enforcing.phone "$p"
plutil -insert CFBundleVersion -string 8 "$p"
plutil -insert CFBundlePackageType -string APPL "$p"
codesign -f -s - --entitlements ../../vz.plist "$b"
codesign --verify --strict "$b"
"$bin" --check-usb
"$bin" --check-profiles
mv "$b" "$app"
