# Headless smoke test

One command:

```sh
./scripts/smoke.sh
```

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
uses QEMU TCG. On a box with 8 vCPUs and about 4 GB free RAM the smoke profile
uses 1536 MiB guest RAM and 2 vCPUs.

```sh
sudo apt-get update
sudo apt-get install -y qemu-system-x86 qemu-utils adb python3 curl \
  libarchive-tools liblz4-1 aapt apksigner zipalign default-jdk-headless \
  openssl build-essential dosfstools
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
| `GW_MEMORY_MIB` | 1536 | Guest RAM, sized for a 4 GB host |
| `GW_CPUS` | 2 | Guest vCPUs |
| `GW_MEDIA_ROOT` | `~/.local/share/gawai/native/lineage24` (`%LOCALAPPDATA%\Gawai\native\lineage24` on Windows) | Image cache |

ADB is bound only for this smoke path, and only on localhost. The default
interactive launch still has no NIC.

The script builds an enforcing ramdisk from the pinned upstream image. The ISO
GRUB default is permissive and is not used. A pass requires `sys.boot_completed`,
ADB on localhost, and a successful sample APK install. If the guest stops
earlier, the script exits nonzero and leaves `run-smoke/serial.log`.
