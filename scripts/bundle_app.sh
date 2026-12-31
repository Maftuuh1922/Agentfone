#!/bin/bash
# Bangun "Gawai.app" (host native AppKit) dan pasang ke ~/Applications.
# Pemakaian: scripts/bundle_app.sh [TARGET.app]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$HOME/Applications/Gawai.app}"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n 1)"
export PATH="$HOME/.cargo/bin:$PATH"

cd "$ROOT"
cargo build --release --offline

if [ ! -f "$ROOT/assets/AppIcon.icns" ]; then
    python3 "$ROOT/scripts/make_icon.py"
fi

rm -rf "$OUT"
mkdir -p "$OUT/Contents/MacOS" "$OUT/Contents/Resources"
cp "$ROOT/target/release/gawai" "$OUT/Contents/MacOS/gawai"
cp "$ROOT/assets/AppIcon.icns" "$OUT/Contents/Resources/AppIcon.icns"
chmod +x "$OUT/Contents/MacOS/gawai"

cat > "$OUT/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>id</string>
    <key>CFBundleDisplayName</key>
    <string>Gawai</string>
    <key>CFBundleExecutable</key>
    <string>gawai</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>dev.muhammadmaftuh.gawai</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>Gawai</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.utilities</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
    <key>NSHumanReadableCopyright</key>
    <string>© 2026 Muhammad Maftuh — Gawai ${VERSION}</string>
</dict>
</plist>
PLIST

if [ "$(uname -m)" = x86_64 ]; then
    cp "$ROOT/native/vz.sh" "$OUT/Contents/Resources/vz.sh"
    xcrun clang -fobjc-arc -fblocks -framework Foundation -framework Virtualization "$ROOT/native/vz.m" -o "$OUT/Contents/MacOS/gawai-vz"
    codesign -s - --force --entitlements "$ROOT/native/vz.plist" "$OUT/Contents/MacOS/gawai-vz"
fi
codesign --force --sign - "$OUT" >/dev/null
echo "ok: $OUT (Gawai ${VERSION}, $(stat -f%z "$OUT/Contents/MacOS/gawai") byte)"
