#!/bin/bash
# Headless Gawai smoke test.
# Fetch or reuse the pinned virtio x86_64 guest, boot enforcing, wait for
# the real launcher, check ADB on localhost, install a sample APK, shut down.
# Exits nonzero on any failure.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$root"

timeout_s=${GW_SMOKE_TIMEOUT:-1800}
memory_mib=${GW_MEMORY_MIB:-2560}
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
need qemu-img
need adb
need curl
need debugfs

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
if [ ! -f "$media/x86_64/vda.img" ] || [ ! -f "$media/x86_64/READY" ]; then
  python3 -B native/lineage24/prepare_virtio_x86.py --download
else
  python3 -B native/lineage24/prepare_virtio_x86.py --verify
fi
[ -f "$media/x86_64/vda.img" ] || fail "vda.img missing after fetch"
[ -f "$media/x86_64/vdb.img" ] || fail "vdb.img missing after fetch"

# Boot writable copies so the pinned golden disks stay unchanged.
session="$logdir/session"
rm -rf "$session"
mkdir -p "$session/x86_64"
cp "$media/x86_64/vda.img" "$session/x86_64/vda.img"
cp "$media/x86_64/vdb.img" "$session/x86_64/vdb.img"
cp "$media/x86_64/efi_vars.fd" "$session/x86_64/efi_vars.fd"
chmod u+w "$session/x86_64/"*
python3 -B - <<PY
from pathlib import Path
import importlib.util
spec = importlib.util.spec_from_file_location(
    "prepare_virtio_x86", Path("native/lineage24/prepare_virtio_x86.py")
)
prep = importlib.util.module_from_spec(spec)
spec.loader.exec_module(prep)
prep.enable_smoke_profile(Path("$session/x86_64/vda.img"))
PY
export GW_MEDIA_ROOT="$session"

echo "== sample apk =="
apk="$logdir/gawai-smoke.apk"
sh "$root/scripts/make_smoke_apk.sh" "$apk"

echo "== boot =="
boot_started=$(date +%s)
: > "$serial"
GW_ISO_BOOT=0 "$host" print-args --guest "$guest" --adb > "$logdir/qemu.cmd"
if grep -q permissive "$logdir/qemu.cmd"; then
  fail "refusing a QEMU command line that mentions permissive"
fi
mapfile -t qemu_argv < <(GW_ISO_BOOT=0 "$host" print-args --guest "$guest" --adb)
# print-args writes the qemu binary on the first line.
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
  # Serial may not print boot_completed. ADB is the reliable gate.
  adb connect "127.0.0.1:$adb_port" >/dev/null 2>&1 || true
  state=$(adb -s "127.0.0.1:$adb_port" get-state 2>/dev/null || true)
  if [ "$state" = device ]; then
    boot=$(adb -s "127.0.0.1:$adb_port" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')
    if [ "$boot" = 1 ]; then
      home_ok=1
      break
    fi
  fi
  sleep 5
done
[ "$home_ok" = 1 ] || { tail -50 "$serial" >&2 || true; fail "timed out waiting for Home/boot_completed"; }
echo "guest reports boot completed"
echo "boot_seconds=$(( $(date +%s) - boot_started ))"
if grep -q 'enforcing=1' "$serial"; then
  echo "SELinux enforcing confirmed on serial"
fi
if grep -q 'permissive=1' "$serial"; then
  fail "guest entered SELinux permissive"
fi
if grep -q "Service 'zygote'.*SIGKILL" "$serial"; then
  fail "zygote was killed by the framework watchdog"
fi

echo "== adb =="
adb start-server >/dev/null
adb_ok=0
while [ "$(date +%s)" -lt "$deadline" ]; do
  adb connect "127.0.0.1:$adb_port" >/dev/null 2>&1 || true
  state=$(adb -s "127.0.0.1:$adb_port" get-state 2>/dev/null || true)
  if [ "$state" = device ]; then
    boot=$(adb -s "127.0.0.1:$adb_port" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')
    selinux=$(adb -s "127.0.0.1:$adb_port" shell getenforce 2>/dev/null | tr -d '\r')
    multiplier=$(adb -s "127.0.0.1:$adb_port" shell getprop ro.hw_timeout_multiplier 2>/dev/null | tr -d '\r')
    if [ "$boot" = 1 ]; then
      [ "$selinux" = Enforcing ] || fail "SELinux is $selinux"
      [ "$multiplier" = 10 ] || fail "ro.hw_timeout_multiplier is ${multiplier:-unset}"
      adb_ok=1
      break
    fi
  fi
  sleep 5
done
[ "$adb_ok" = 1 ] || fail "ADB did not become ready on 127.0.0.1:$adb_port"

# First boot lands on Lineage Setup Wizard. Finish it on the smoke copy only.
adb -s "127.0.0.1:$adb_port" shell settings put global device_provisioned 1 >/dev/null
adb -s "127.0.0.1:$adb_port" shell settings put secure user_setup_complete 1 >/dev/null
adb -s "127.0.0.1:$adb_port" shell pm disable-user --user 0 org.lineageos.setupwizard >/dev/null 2>&1 || true

echo "== home launcher =="
home_timeout_s=${GW_HOME_TIMEOUT:-300}
home_deadline=$(( $(date +%s) + home_timeout_s ))
launcher_ok=0
while [ "$(date +%s)" -lt "$home_deadline" ] && [ "$(date +%s)" -lt "$deadline" ]; do
  adb -s "127.0.0.1:$adb_port" shell wm dismiss-keyguard >/dev/null 2>&1 || true
  adb -s "127.0.0.1:$adb_port" shell input keyevent KEYCODE_HOME >/dev/null 2>&1 || true
  adb -s "127.0.0.1:$adb_port" shell am start -a android.intent.action.MAIN -c android.intent.category.HOME >/dev/null 2>&1 || true
  resumed=$(adb -s "127.0.0.1:$adb_port" shell dumpsys activity activities 2>/dev/null | tr -d '\r' | grep -E 'topResumedActivity|ResumedActivity:' | head -5 || true)
  focus=$(adb -s "127.0.0.1:$adb_port" shell dumpsys window 2>/dev/null | tr -d '\r' | grep -E 'mCurrentFocus|mFocusedApp|mDreamingLockscreen' | head -8 || true)
  echo "$resumed"
  echo "$focus"
  if echo "$resumed$focus" | grep -q 'FallbackHome'; then
    sleep 3
    continue
  fi
  if echo "$resumed" | grep -Eq 'com\.android\.launcher3/[^[:space:]]*QuickstepLauncher|com\.android\.launcher3/\.Launcher' \
    && echo "$focus" | grep -Eq 'mFocusedApp=.*com\.android\.launcher3/[^[:space:]]*QuickstepLauncher|mFocusedApp=.*com\.android\.launcher3/\.Launcher|mCurrentFocus=.*com\.android\.launcher3/[^[:space:]]*QuickstepLauncher' \
    && echo "$focus" | grep -q 'mDreamingLockscreen=false'; then
    launcher_ok=1
    break
  fi
  sleep 3
done
[ "$launcher_ok" = 1 ] || fail "real Home launcher was not resumed"

echo "== install sample apk =="
adb -s "127.0.0.1:$adb_port" install -r "$apk"
adb -s "127.0.0.1:$adb_port" shell pm path dev.gawai.smoke | grep -q dev.gawai.smoke || fail "sample APK is not installed"

echo "== shutdown =="
adb -s "127.0.0.1:$adb_port" shell reboot -p >/dev/null 2>&1 || true
sleep 3
cleanup
qemu_pid=""
echo "SMOKE PASS"
