# Windows host

Gawai on Windows uses the shared Rust host and QEMU. WHPX is preferred.
If Windows Hypervisor Platform is missing or QEMU cannot start WHPX, Gawai
warns and falls back to TCG.

SELinux stays enforcing. Do not boot the live ISO GRUB default; that entry is
permissive.

## Requirements

- Windows 10 2004 or later, or Windows 11, x86_64
- Rust MSVC toolchain (`rustup` default on Windows) or the GNU toolchain
- Python 3
- QEMU for Windows with `qemu-system-x86_64.exe`
- For the headless smoke test: `adb`, a JDK (`keytool`), and Android
  `aapt`/`zipalign`/`apksigner` or a network fetch of platform-28
- About 12 GiB free for guest media

QEMU is GPL-2.0 and is **not** bundled in the Gawai zip. Install it yourself:

```powershell
winget install -e --id SoftwareFreedomConservancy.QEMU
```

CI uses `.\scripts\install-qemu-windows.ps1`, which tries winget and then the
official silent installer after a SHA-512 check.

Or use the official Windows installer from <https://qemu.weilnetz.de/w64/>.
Gawai looks on `PATH`, then `%ProgramFiles%\qemu\`, then `GW_QEMU`.

Optional hardware acceleration, Administrator PowerShell, then reboot:

```powershell
DISM /online /Enable-Feature /FeatureName:HypervisorPlatform /All
```

GitHub-hosted `windows-latest` runners usually have no WHPX. CI uses TCG.

## Install from a checkout

```powershell
git clone https://github.com/Maftuuh1922/Gawai.git
cd Gawai
.\scripts\install-windows.ps1 -InstallQemu
.\target\release\gawai.exe detect --guest x86_64
.\target\release\gawai.exe doctor --guest x86_64
```

`install-windows.ps1` copies `gawai.exe` to `%LOCALAPPDATA%\Gawai\bin` and
adds that directory to the user PATH.

Portable zip, still without QEMU or Android images:

```powershell
.\scripts\package-windows.ps1
```

The zip is `dist\gawai-windows-x86_64.zip`. Unzip it, install QEMU, then run
`gawai.exe detect`.

## Guest media

Default cache: `%LOCALAPPDATA%\Gawai\native\lineage24`

```powershell
$env:GW_MEDIA_ROOT = "$env:LOCALAPPDATA\Gawai\native\lineage24"
python native\lineage24\prepare.py --download
python scripts\make_enforcing_ramdisk.py
```

See [MEDIA.md](MEDIA.md). Images are downloaded and hash-checked. They are
not stored in git.

## Run

Interactive, still offline by default:

```powershell
$env:GW_MEDIA_ROOT = "$env:LOCALAPPDATA\Gawai\native\lineage24"
gawai run --guest x86_64 --display
```

Force TCG:

```powershell
$env:GW_ACCEL = "tcg"
gawai run --guest x86_64 --display
```

Headless smoke, ADB on `127.0.0.1` only:

```powershell
.\scripts\smoke.ps1
```

Leave `GW_SMOKE_TIMEOUT` at 1800 seconds or higher. TCG boots of Android 17
can take many minutes.

## Build toolchains

MSVC, recommended:

```powershell
rustup default stable-x86_64-pc-windows-msvc
cargo build --release -p gawai-host -p gawai-apk
```

GNU:

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
cargo +stable-x86_64-pc-windows-gnu build --release -p gawai-host -p gawai-apk
```

Portable tests:

```powershell
.\scripts\test.ps1
```
