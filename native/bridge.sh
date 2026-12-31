#!/bin/sh
set -eu
cd "$(dirname "$0")"
d=$(mktemp -d)
trap 'rm -rf "$d/avd"; rm -f "$d/staging.img" "$d/staging.img.1" "$d/staging.img.9" "$d/pipeprobe" "$d/boot.img" "$d/gfx"; rmdir "$d"' EXIT
check=${1:-}
frame_flag=
unset GW_LIVE
case "$check" in
    --live|--window) export GW_LIVE="${check#--}"; frame_flag='-DGW_FRAME -DGW_LIVE'; check=--hwc ;;
    --frame) frame_flag=-DGW_FRAME; check=--hwc ;;
    ""|--local|--hwc|--avd|--require-devices) ;;
    *) exit 2 ;;
esac
sdk="$HOME/Library/Android/sdk"
set -- "$sdk"/ndk/*/toolchains/llvm/prebuilt/darwin-x86_64/bin/x86_64-linux-android30-clang
"$1" -static -Os -Wall $frame_flag pipeprobe.c -o "$d/pipeprobe"
export GW_NAT_IMAGE="$d/boot.img" GW_PIPE_TEST=1
gzip -dc "$sdk/system-images/android-30/google_apis/x86_64/ramdisk.img" > "$GW_NAT_IMAGE"
(cd "$d"; printf 'pipeprobe\n' | cpio -o -H newc >> boot.img)
if [ "$check" = --avd ] || [ "$check" = --local ] || [ "$check" = --hwc ]; then
    cache="$HOME/Library/Application Support/Gawai/native/api30-x86_64"
    manifest="$PWD/avd30.sha256"
    mkdir "$d/avd"
    if [ "$check" = --avd ]; then
    adb() { "$sdk/platform-tools/adb" -s emulator-5554 "$@"; }
    adb emu avd name | tr -d '\r' | grep -qx Android_Ultra_Ringan
    [ "$(adb shell getprop ro.build.version.sdk)" = 30 ]
    [ "$(adb shell getprop ro.product.cpu.abi)" = x86_64 ]
    for file in /vendor/lib64/libqemupipe.ranchu.so /system/bin/linker64 /system/lib64/libc.so /system/lib64/libm.so /system/lib64/libdl.so /system/lib64/libdl_android.so /system/lib64/liblog.so /system/lib64/libc++.so; do
        adb exec-out cat "$file" > "$d/avd/${file##*/}"
        file "$d/avd/${file##*/}" | grep -q 'ELF 64-bit.*x86-64'
    done
    (cd "$d/avd" && shasum -a 256 -c "$manifest")
    (umask 077; mkdir -p "$cache"; cp "$d/avd/"* "$cache/")
    else
        while read -r digest name; do cp "$cache/$name" "$d/avd/$name"; done < "$manifest"
        (cd "$d/avd" && shasum -a 256 -c "$manifest")
    fi
    chmod 755 "$d/avd/linker64"
    if [ "$check" = --hwc ]; then
        export GW_PIPE_STAGE="$d/staging.img"
        mkfile -n 16m "$GW_PIPE_STAGE"
        (cd "$cache/hwc" && shasum -a 256 -c hwc.sha256 >/dev/null)
        cp "$cache/hwc/"*.so "$d/avd/"
        "$1" -Os -Wall $frame_flag hwclient.c -Wl,--export-dynamic -Wl,--dynamic-linker=/avd/linker64 -ldl -llog -Wl,-Bstatic -lz -Wl,-Bdynamic -o "$d/avd/client"
    else
    "$1" -Os -Wall avdpipe.c -Wl,--dynamic-linker=/avd/linker64 -L"$d/avd" -lqemupipe.ranchu -o "$d/avd/client"
    fi
    (cd "$d"; printf '%s\n' avd avd/* | cpio -o -H newc >> boot.img)
fi
lib="$sdk/emulator/lib64"
"$HOME/.cargo/bin/rustc" --edition=2021 gfx.rs -L "native=$lib" -C "link-arg=-Wl,-rpath,$lib" -C "link-arg=-Wl,-rpath,$lib/gles_angle" -C "link-arg=-Wl,-rpath,$lib/vulkan" -o "$d/gfx"
if [ -n "$frame_flag" ]; then check=--frame; fi
python3 -B bridge.py "$d/gfx" $check
