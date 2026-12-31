#!/bin/sh
set -eu
umask 077
cd "$(dirname "$0")"
a="${GW_STAGE_DIR:-$HOME/Applications}/Gawai Native.app"
[ ! -e "$a" ] || { printf 'Bundle sudah ada, tidak ditimpa\n'; exit 1; }
w=$(mktemp -d "$TMPDIR/ln-native.XXXXXXXX")
sh prepare.sh "$w"
sh build.sh "$w"
sh test.sh "$w"
if [ -z "${GW_STAGE_DIR:-}" ]; then sh test_data.sh "$w"; fi
b="$w/Gawai Native.app/Contents"
mkdir -p "$b/MacOS" "$b/Resources"
cp "$w/kernel" "$w/initrd.img" "$b/Resources/"
cp "$w/lineage" "$b/MacOS/GawaiNative"
cp "$HOME/Applications/Gawai.app/Contents/Resources/AppIcon.icns" "$b/Resources/"
p="$b/Info.plist"
plutil -create xml1 "$p"
plutil -insert CFBundleName -string 'Gawai Native' "$p"
plutil -insert CFBundleIconFile -string AppIcon "$p"
plutil -insert CFBundleExecutable -string GawaiNative "$p"
plutil -insert CFBundleIdentifier -string local.gawai.lineage "$p"
plutil -insert CFBundlePackageType -string APPL "$p"
plutil -insert CFBundleVersion -string 1 "$p"
if [ "${GW_LOW_MEMORY:-0}" = 1 ]; then plutil -insert GawaiLowMemory -bool true "$p"; fi
if [ -n "${GW_MCP_BIN:-}" ]; then
    install -m 700 "$GW_MCP_BIN" "$b/MacOS/gawai-native-mcp"
    codesign -f -s - "$b/MacOS/gawai-native-mcp"
fi
codesign -f -s - --entitlements vm.plist "$w/Gawai Native.app"
codesign --verify --strict "$w/Gawai Native.app"
if [ -z "${GW_STAGE_DIR:-}" ]; then "$b/MacOS/GawaiNative" --app-check; fi
mv "$w/Gawai Native.app" "$a"
if [ -z "${GW_STAGE_DIR:-}" ]; then open "$a"; fi
