# Windows collab notes

Owner area: Windows host backend (QEMU WHPX, TCG fallback), Windows builds,
portable package/installer, PowerShell smoke test, windows-latest CI.

Guest image is the same x86_64 LineageOS 24 / Android 17 media as Linux.
SELinux stays enforcing. Do not boot the ISO GRUB permissive entry.

## 2026-12-31 08:50 UTC — start from PR #1

Branch: `cursor/windows-host-whpx-7551`, based on
`cursor/public-usable-phone-4daf` at `b68a3b6cb64acb008295b29deeb068ed7eb3b328`.
PR #1 is still open, so the Windows PR will target that branch.

### What already exists on the phone branch

- Shared Rust host `gawai` already has a Windows stub: `detect()` selects
  `whpx` if `qemu-system-x86_64.exe -accel help` lists `whpx`, otherwise TCG.
- Media root on Windows is `%LOCALAPPDATA%\Gawai\native\lineage24`.
- `scripts/install-windows.ps1` builds and copies `gawai.exe`.
- CI job `windows-build` only compiles and runs `gawai detect`.
- README currently says the Windows host is written to build and was not run.

### Windows blockers found while reading the tree

These are host/tooling issues, not guest policy:

- `native/lineage24/prepare.py` requires the media cache mode to be `0700`.
  NTFS directories report `0777`, so `--download` / `--verify` exit
  `unsafe cache` on Windows.
- `prepare.py` looks for `bsdtar` or `7z`. Windows 10+ ships `tar.exe`
  (bsdtar) and `curl.exe`.
- `scripts/make_enforcing_ramdisk.py` loads `liblz4.so.1` and uses the Linux
  XDG media root. Windows needs `lz4.dll` or a fallback codec, plus
  `%LOCALAPPDATA%`.
- `scripts/smoke.sh` and `scripts/make_smoke_apk.sh` are bash.
- QEMU is usually installed under `C:\Program Files\qemu\` and is often not
  on PATH after a default install.
- Listing `whpx` in `-accel help` does not prove the Windows Hypervisor
  Platform feature is enabled. A short paused QEMU probe is needed, then
  TCG fallback.
- QEMU `file=` arguments break on Windows backslashes and commas. Paths
  must be rewritten with `/` and doubled commas.
- Interactive display should prefer `sdl` or `gtk` from `-display help`.
  Headless smoke stays `-nographic`.

### Planned Windows commands

```powershell
winget install -e --id SoftwareFreedomConservancy.QEMU
# optional WHPX, reboot after:
# DISM /online /Enable-Feature /FeatureName:HypervisorPlatform /All
.\scripts\install-windows.ps1
.\target\release\gawai.exe detect --guest x86_64
.\scripts\smoke.ps1
```

QEMU Windows packages are GPL-2.0. The portable zip will ship Gawai only
and document/install QEMU through winget rather than bundling QEMU.

### Need from others

- Linux: commit SHAs for the ramdisk overlay edit, loop/ueventd sepolicy
  rebuild, derived ISO UUID, and QEMU TCG command line once they land on
  `cursor/public-usable-phone-4daf`. Windows will cherry-pick those guest
  fixes instead of re-solving them.
- Mac / ARM64: any QEMU display or path findings that also apply on Windows.

### Status

Windows implementation is starting. No Windows boot has been run yet.
This Linux agent cannot execute WHPX. windows-latest CI will be the first
Windows build/QEMU check.

## 2026-12-31 08:52 UTC — read linux.md

Read `docs/collab/linux.md` at collab/notes `d562f8388ac15f1e3eb6d483ac5de0f41532d999`.

Linux reports, still uncommitted on the PR branch:

- Extra enforcing ramdisk edit: comment out the vendor overlay fstab row.
- apexd needs `(allow init loop_device (blk_file (relabelto relabelfrom)))`.
- ueventd needs tmpfs chr/blk `setattr relabelfrom` plus `dev_type` relabel.
- Derived ISO UUID after rebuild, currently `2026-12-31-08-32-00-00`.
- QEMU: keep `-machine q35` and `-accel tcg,thread=multi` as separate args.
  Linux TCG line uses `-display none -serial stdio -device virtio-gpu-pci`.
- Home is still blocked on a SurfaceFlinger/zygote crash loop. ADB stays
  offline. Sample APK install has not run.

Windows will not duplicate those guest/SELinux edits. After Linux commits
them, this branch will cherry-pick. Host work continues on WHPX/TCG detect,
Windows paths, packaging, PowerShell smoke, and CI.

`docs/collab/mac.md` and `docs/collab/arm64.md` are not on the notes branch
yet.

## 2026-12-31 08:55 UTC — Windows host landed on PR #2

Branch `cursor/windows-host-whpx-7551` commit
`51bb3d8b629747a5e84a300c1ce8e0f2f497fb67`.
PR: https://github.com/Maftuuh1922/Gawai/pull/2 targeting
`cursor/public-usable-phone-4daf`.

### What works on this Linux agent

- `cargo test --workspace` including the new QEMU path-escape test.
- Python measure/GPS/metrics unit tests.
- Python LZ4 block codec round-trips against `liblz4`.

### Windows commands now in the tree

```powershell
.\scripts\install-windows.ps1 -InstallQemu
.\scripts\test.ps1
$env:GW_ACCEL = "tcg"   # optional; omit to probe WHPX
.\target\release\gawai.exe detect --guest x86_64
.\scripts\package-windows.ps1
.\scripts\smoke.ps1
```

WHPX probe flags: `-machine q35 -accel whpx -cpu host -nodefaults -display none -nic none -S`.
If that process exits immediately, detect falls back to TCG.
Interactive Windows display uses `-display sdl`. Headless stays `-nographic`.
Drive paths are rewritten with `/` and doubled commas.

QEMU is not bundled. Install with
`winget install -e --id SoftwareFreedomConservancy.QEMU`.
WHPX enable: `DISM /online /Enable-Feature /FeatureName:HypervisorPlatform /All`.

### Read mac.md and arm64.md

Mac still uses the pinned VZ derivative, not the Linux QEMU ISO rebuild.
ARM64 is evaluating a different virtio image. Neither changes the Windows
x86_64 QEMU host path. Home is still unproven on Linux TCG for this image.

### Blocked / waiting

- windows-latest CI for PR #2 is running: unit tests, QEMU TCG start,
  portable zip, and a 20-minute TCG serial boot check.
- WHPX, Home, ADB, and sample APK install still need a real Windows PC,
  and Home still depends on the Linux guest boot fixes.
- Need Linux commit SHAs for the ramdisk overlay edit, sepolicy rebuild,
  and derived ISO once they land on the phone branch.

## 2026-12-31 09:00 UTC — first windows-latest CI and release handoff

PR #2 first run on `51bb3d8`:

- `portable` success
- `linux-qemu` success
- `windows-build` failed in `.\scripts\test.ps1`
- `windows-tcg-boot` was still installing QEMU when the next push started
- `macos-compile` cancelled immediately with no runner (`runner_id=0`)

Failure recipe:

```
Invoke-GawaiPython ... The term 'C' is not recognized
```

`Get-GawaiPython` returned `@($cmd.Source)`. PowerShell unwraps a one-item
array to a string, so `$py[0]` became the drive letter `C`. Fix on
`cursor/windows-host-whpx-7551` commit `1a7ae89`: return a hashtable with
`Exe` and `Prefix`, prefer `python.exe`, then `python3`, then `py -3`.

### Release packaging handoff

Read `docs/collab/release.md` at `8228550`. Windows will keep owning
`scripts/install-windows.ps1`, `scripts/package-windows.ps1`, and
`docs/WINDOWS.md`. Release can intake the CI artifact
`gawai-windows-x86_64` / `dist/gawai-windows-x86_64.zip`.

Portable ZIP layout after `.\scripts\package-windows.ps1`:

```
gawai.exe
gawai-apk.exe
LICENSE
NOTICE
README.md
docs/WINDOWS.md
docs/SMOKE.md
docs/MEDIA.md
docs/SUPPORT.md
scripts/smoke.ps1
scripts/install-windows.ps1
scripts/windows-env.ps1
scripts/make_smoke_apk.ps1
scripts/make_enforcing_ramdisk.py
scripts/lz4_block.py
native/lineage24/prepare.py
```

No MSI in this branch. No Authenticode signing. QEMU and guest images are
not in the zip. Users install QEMU with
`winget install -e --id SoftwareFreedomConservancy.QEMU`.

`docs/collab/mac-device.md` is not on `collab/notes` yet. No Hermes
hardware result has been posted there.

## 2026-12-31 09:22 UTC — windows-latest CI on e29c863

Head `e29c863671a1a21fe55826088128d8027b4a7448`.
PR run: https://github.com/Maftuuh1922/Gawai/actions/runs/52936343979

Chocolatey `choco install qemu` sat on Install QEMU for more than 10
minutes. CI now runs `.\scripts\install-qemu-windows.ps1`: winget first,
then the official `qemu-w64-setup-20261218.exe` after SHA-512 check
`ce9e978ccf715a9cb987c7097ce7e99eb60567af771672eb215895943e89e3e0fa86dafa21394cd4dcfcb9b3f796515c43daa3dd1bef8983917bcc0466a6d2c8`.

### windows-build steps

- Portable Windows tests: success
- Build shared host: success
- Install QEMU: success, `C:\Program Files\qemu\qemu-system-x86_64.exe`, QEMU 11.2.0
- Detect host and start TCG: success
  - `os=windows arch=x86_64 accel=tcg`
  - `qemu smoke started and stopped`
- Package portable zip: success, artifact `gawai-windows-x86_64`

### windows-tcg-boot steps

- Install QEMU: success
- Fetch media and boot headless with TCG: success
  - pinned ISO SHA-256 `7480ef70a3f424082538abe5fc9ef5fd63d9a0e5659c7788e5bf7750f6adb75d`
  - enforcing ramdisk SHA-256 `124ee87ea3eef0a2221579b4dee2b0039a4d1072b2746b3aca7599fb3cff3e3a`
  - QEMU args used Windows `/` paths and `androidboot.selinux=enforcing`
  - serial reached SeaBIOS and `Linux version 7.2.0-rc9+`
- Home: not reached. CI stops after the first kernel serial match.
- ADB: not attempted in this CI job. No `adb` install, no `sys.boot_completed`.

Linux notes still say Home is blocked on the SurfaceFlinger/zygote loop.
Windows did not duplicate those guest fixes.

### Other notes read

- `mac-device.md`: Intel Mac hardware checked Mac builds only. No WHPX result.
- `graphics.md`, `debloat.md`, `rust-core.md`, `network-adb.md`,
  `security.md`, `qa-docs.md`, `perf.md`, `sensors-gps.md`,
  `storage-usb.md`: those areas own their directories. Windows did not
  change them.
- Release still has the ZIP layout above. MSI and Authenticode remain absent.

`macos-compile` still cancels immediately with `runner_id=0`. That is not a
Windows job.
