#!/bin/sh
set -eu
umask 077
cd "$(dirname "$0")"
app="${GW_LAB_DEST:-$HOME/Applications/Gawai 24 Lab.app}"
[ ! -e "$app" ] || { printf 'Already installed; not overwriting\n'; exit 1; }
sh test.sh
w=$(mktemp -d "$TMPDIR/gw24.XXXXXXXX")
b="$w/Gawai 24 Lab.app"
mkdir -p "$b/Contents/MacOS" "$HOME/Applications"
cp "$HOME/Library/Application Support/Gawai/native/lineage24/trial" "$b/Contents/MacOS/Gawai24Lab"
p="$b/Contents/Info.plist"
plutil -create xml1 "$p"
plutil -insert CFBundleName -string 'Gawai 24 Lab' "$p"
plutil -insert CFBundleExecutable -string Gawai24Lab "$p"
plutil -insert CFBundleIdentifier -string local.gawai.lab24 "$p"
plutil -insert CFBundleVersion -string 1 "$p"
plutil -insert CFBundlePackageType -string APPL "$p"
codesign -f -s - --entitlements vz.plist "$b"
codesign --verify --strict "$b"
"$b/Contents/MacOS/Gawai24Lab" --lab-check
mv "$b" "$app"
if [ "${GW_STAGE_ONLY:-0}" != 1 ]; then open "$app"; fi
