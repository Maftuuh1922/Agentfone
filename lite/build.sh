set -eu
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
sh fixture.sh >out-dex.txt
unzip -p out/demo.apk classes.dex | cmp - out/classes.dex
rustc --test dex.rs -o out/tests
out/tests
rustc -C opt-level=z -C panic=abort --crate-type staticlib dex.rs -o out/libdex.a
b="out/Gawai Lite Demo.app"
mkdir -p "$b/Contents/MacOS"
p="$b/Contents/Info.plist"
plutil -create xml1 "$p"
plutil -insert CFBundleIdentifier -string local.gawai.litedemo "$p"
plutil -insert CFBundleExecutable -string GawaiLite "$p"
plutil -insert CFBundlePackageType -string APPL "$p"
f="$b/Contents/MacOS/GawaiLite"
clang -Os -fobjc-arc -framework Cocoa -Wl,-dead_strip host.m out/libdex.a -o "$f"
strip -x "$f"
codesign -fs - "$b"
codesign --verify --strict "$b"
for n in 1 2 3; do "$f" --test; done
du -sh "$b"
