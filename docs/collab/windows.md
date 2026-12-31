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
