# Headless smoke test

One command:

```sh
./scripts/smoke.sh
```

On Linux, it builds the Rust host, fetches or verifies the pinned LineageOS 24
`virtio_x86_64` disk, boots headless with SELinux enforcing, waits for
`sys.boot_completed`, checks ADB on `127.0.0.1:5555`, requires
`com.android.launcher3` QuickstepLauncher to be resumed and focused, installs a
sample APK, then shuts the guest down. Any failed step exits nonzero.

Windows:

```powershell
.\scripts\smoke.ps1
```

It builds the Rust host, fetches or verifies the pinned x86_64 LineageOS 24
live image, boots headless, waits for Home/`sys.boot_completed`, checks ADB on
`127.0.0.1:5555`, installs a sample APK, then shuts the guest down. Any failed
step exits nonzero.

ARM64 uses the same gates:

```sh
./scripts/smoke_arm64.sh
```

See [ARM64.md](ARM64.md).

## Debian 13 x86_64 without KVM

This path is the supported fallback. If `/dev/kvm` is missing, Gawai warns and
uses QEMU TCG. The smoke profile uses 3072 MiB guest RAM and 2 vCPUs. The smoke copy skips the boot animation
and sets `ro.hw_timeout_multiplier=10` so TCG boots are not killed by the
default 60 second framework watchdog.

```sh
sudo apt-get update
sudo apt-get install -y qemu-system-x86 qemu-utils ovmf adb python3 curl \
  e2fsprogs aapt apksigner zipalign default-jdk-headless \
  openssl build-essential
# Rust from https://rustup.rs if cargo is not already installed
git clone https://github.com/Maftuuh1922/Gawai.git
cd Gawai
git checkout cursor/public-usable-phone-4daf   # or main after merge
./scripts/smoke.sh
```

Leave `GW_SMOKE_TIMEOUT` at 1800 seconds or higher. TCG boots of Android 17
can take many minutes.

Useful overrides:

| Variable | Default | Purpose |
| --- | --- | --- |
| `GW_SMOKE_TIMEOUT` | 1800 | Seconds to wait for Home and ADB |
| `GW_MEMORY_MIB` | 3072 | Guest RAM for the TCG smoke boot |
| `GW_HOME_TIMEOUT` | 300 | Seconds to wait for QuickstepLauncher |
| `GW_CPUS` | 2 | Guest vCPUs |
| `GW_MEDIA_ROOT` | `~/.local/share/gawai/native/lineage24` (`%LOCALAPPDATA%\Gawai\native\lineage24` on Windows) | Image cache |

ADB is bound only for this smoke path, and only on localhost. The default
interactive launch still has no NIC.

The pinned golden disks stay read-only. Smoke boots a writable copy, keeps
`android_selinux_permissive=0`, and binds ADB only on localhost. A pass requires
`sys.boot_completed`, SELinux `Enforcing`, QuickstepLauncher resumed and focused
after dismissing the keyguard and sending HOME, and a successful sample APK
install. `FallbackHome` does not count as Home. If the guest stops earlier, the
script exits nonzero and leaves `run-smoke/serial.log`.
