#!/bin/bash
# Headless Gawai smoke test.
# Build the host, fetch or reuse the pinned guest image, boot to Home,
# check ADB on localhost, install a sample APK, shut down.
# Exits nonzero on any failure.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$root"

timeout_s=${GW_SMOKE_TIMEOUT:-1800}
memory_mib=${GW_MEMORY_MIB:-1536}
cpus=${GW_CPUS:-2}
adb_port=${GW_ADB_PORT:-5555}
guest=${GW_GUEST_ARCH:-x86_64}
media=${GW_MEDIA_ROOT:-}
if [ -z "$media" ]; then
  if [ "$(uname -s)" = Darwin ]; then
    media="$HOME/Library/Application Support/Gawai/native/lineage24"
  else
    media="${XDG_DATA_HOME:-$HOME/.local/share}/gawai/native/lineage24"
  fi
fi
export GW_MEDIA_ROOT="$media"
export GW_MEMORY_MIB="$memory_mib"
export GW_CPUS="$cpus"
logdir=${GW_SMOKE_LOGDIR:-"$root/run-smoke"}
mkdir -p "$logdir"
serial="$logdir/serial.log"
qemu_pid=""

cleanup() {
  if [ -n "$qemu_pid" ] && kill -0 "$qemu_pid" 2>/dev/null; then
    kill "$qemu_pid" 2>/dev/null || true
    sleep 2
    kill -9 "$qemu_pid" 2>/dev/null || true
    wait "$qemu_pid" 2>/dev/null || true
  fi
  adb disconnect "127.0.0.1:$adb_port" >/dev/null 2>&1 || true
}
trap cleanup EXIT INT TERM

fail() { echo "SMOKE FAIL: $*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || fail "missing tool $1"; }

echo "== Gawai headless smoke =="
echo "media $media"
echo "timeout ${timeout_s}s  ram ${memory_mib}MiB  cpus $cpus"

need python3
need cargo
need qemu-system-x86_64
need adb
need curl

if [ ! -e /dev/kvm ] || [ ! -r /dev/kvm ] || [ ! -w /dev/kvm ]; then
  echo "warning: KVM is unavailable. Using QEMU TCG software emulation. This will be slow."
fi

echo "== build =="
cargo build --release -p gawai-host -p gawai-apk
host="$root/target/release/gawai"
"$host" detect --guest "$guest" | tee "$logdir/detect.txt"
if grep -q 'accel=tcg' "$logdir/detect.txt"; then
  echo "warning: accelerator is TCG"
fi

echo "== guest image =="
mkdir -p "$media"
chmod 700 "$media"
if [ ! -f "$media/live.iso" ] || [ ! -f "$media/kernel" ]; then
  python3 -B native/lineage24/prepare.py --download
else
  python3 -B native/lineage24/prepare.py --verify
fi
[ -f "$media/live.iso" ] || fail "live.iso missing after fetch"
[ -f "$media/kernel" ] || fail "kernel missing after fetch"
python3 -B scripts/make_enforcing_ramdisk.py
[ -f "$media/enforcing-ramdisk.img" ] || fail "enforcing ramdisk was not built"

echo "== sample apk =="
apk="$logdir/gawai-smoke.apk"
sh "$root/scripts/make_smoke_apk.sh" "$apk"

echo "== boot =="
: > "$serial"
# Direct kernel boot keeps a serial log. ISO stays attached as a virtio disk.
GW_ISO_BOOT=0 "$host" print-args --guest "$guest" --adb > "$logdir/qemu.cmd"
mapfile -t qemu_argv < <(GW_ISO_BOOT=0 "$host" print-args --guest "$guest" --adb)
"${qemu_argv[@]}" >"$serial" 2>&1 &
qemu_pid=$!
echo "qemu pid $qemu_pid"

deadline=$(( $(date +%s) + timeout_s ))
home_ok=0
while [ "$(date +%s)" -lt "$deadline" ]; do
  if ! kill -0 "$qemu_pid" 2>/dev/null; then
    tail -40 "$serial" >&2 || true
    fail "QEMU exited before Home"
  fi
  if grep -Eq 'sys.boot_completed=1|boot_completed=1|Boot is finished|Starting phase 1000' "$serial"; then
    home_ok=1
    break
  fi
  sleep 5
done
[ "$home_ok" = 1 ] || { tail -50 "$serial" >&2 || true; fail "timed out waiting for Home/boot_completed"; }
echo "serial reports boot completed"

echo "== adb =="
adb start-server >/dev/null
adb_ok=0
while [ "$(date +%s)" -lt "$deadline" ]; do
  adb connect "127.0.0.1:$adb_port" >/dev/null 2>&1 || true
  state=$(adb -s "127.0.0.1:$adb_port" get-state 2>/dev/null || true)
  if [ "$state" = device ]; then
    boot=$(adb -s "127.0.0.1:$adb_port" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')
    if [ "$boot" = 1 ]; then
      adb_ok=1
      break
    fi
  fi
  sleep 5
done
[ "$adb_ok" = 1 ] || fail "ADB did not become ready on 127.0.0.1:$adb_port"

launcher=$(adb -s "127.0.0.1:$adb_port" shell cmd package resolve-activity -a android.intent.action.MAIN -c android.intent.category.HOME 2>/dev/null | tr -d '\r' || true)
echo "home activity: ${launcher:-unknown}"
focus=$(adb -s "127.0.0.1:$adb_port" shell dumpsys window 2>/dev/null | tr -d '\r' | grep -E 'mCurrentFocus|mFocusedApp' | head -5 || true)
echo "$focus"
echo "$focus" | grep -qiE 'launcher|home|FallbackHome|trebuchet' || echo "note: focus line did not name a launcher; boot_completed is the hard gate"

echo "== install sample apk =="
adb -s "127.0.0.1:$adb_port" install -r "$apk"
adb -s "127.0.0.1:$adb_port" shell pm path dev.gawai.smoke | grep -q dev.gawai.smoke || fail "sample APK is not installed"

echo "== shutdown =="
adb -s "127.0.0.1:$adb_port" shell reboot -p >/dev/null 2>&1 || true
sleep 3
cleanup
qemu_pid=""
echo "SMOKE PASS"
