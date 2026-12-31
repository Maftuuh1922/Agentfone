# Gawai Phone

Gawai Phone is an experimental open-source host for **LineageOS 24 (Android 17)**.
The shared core is Rust: USB APK packaging, host detection, and QEMU launch.
macOS also keeps the original AppKit + Virtualization.framework Phone window.

The long-term goal is a very light Android 17 environment. A Git clone is not a
complete installer: guest images are downloaded and hash-checked, not stored in
git.

**Ringkasan (Indonesia).** Gawai bisa dibangun di Mac, Linux, dan Windows.
Linux memakai QEMU. Jika KVM tidak ada, host memberi peringatan dan memakai TCG.
Image Android tidak disertakan. SELinux tetap enforcing. Uji asap headless:
`./scripts/smoke.sh`.

## What works where

| Host | Backend | Status in this tree |
| --- | --- | --- |
| Intel Mac | Virtualization.framework app | Existing Phone UI; needs local media and a Mac to boot |
| Apple Silicon Mac | Virtualization.framework EFI helper | ARM64 media prepared; M-series Home/boot unverified |
| Linux x86_64 | QEMU KVM or TCG | Host builds and runs; TCG fallback is automatic |
| Linux aarch64 | QEMU virt KVM or TCG | Pinned LineageOS 24 ARM64 guest; smoke: `./scripts/smoke_arm64.sh` |
| Windows | QEMU WHPX or TCG | Host is written to build; not run on this Linux agent |

Details: [docs/SUPPORT.md](docs/SUPPORT.md).

## Requirements

Common: Python 3, Rust, Git.

- **Linux smoke / QEMU:** `qemu-system-x86_64`, `adb`, `bsdtar`, `liblz4`,
  `aapt`, `apksigner`, `zipalign`, JDK `keytool`. See [docs/SMOKE.md](docs/SMOKE.md).
- **Linux ARM64 / Apple Silicon guest:** `qemu-system-aarch64`, AAVMF or
  `qemu-efi-aarch64`, `qemu-img`. See [docs/ARM64.md](docs/ARM64.md).
- **Intel Mac app:** Xcode clang, Virtualization.framework, macOS 15+ for USB.
- **Windows:** Rust and QEMU on `PATH`.

Guest media: [docs/MEDIA.md](docs/MEDIA.md). Default interactive launch stays
offline. The smoke test opens ADB on `127.0.0.1` only.

## Build and test

```sh
git clone https://github.com/Maftuuh1922/Gawai.git
cd Gawai
./scripts/test.sh
cargo build --release -p gawai-host -p gawai-apk
./target/release/gawai detect
```

Linux install:

```sh
./scripts/install-linux.sh
```

Headless smoke (build, fetch image, boot, ADB, install APK, shutdown):

```sh
./scripts/smoke.sh
./scripts/smoke_arm64.sh
```

Intel Mac app:

```sh
./scripts/doctor.sh
./native/lineage24/enforcing/devfix/preview.sh
```

## Environment

| Variable | Purpose |
| --- | --- |
| `GW_MEDIA_ROOT` | Guest media cache |
| `GW_MEMORY_MIB` | Guest RAM, default 1536 for a 4 GB host |
| `GW_CPUS` | Guest vCPUs, default 2 |
| `GW_SMOKE_TIMEOUT` | Smoke wait, default 1800 seconds |
| `GW_PREVIEW_DEST` | Mac app install path |
| `GW_CODESIGN_IDENTITY` | Optional Mac signing identity; default ad-hoc |

## Known limitations

- SELinux stays enforcing. The upstream ISO GRUB entry is permissive; Gawai
  does not boot that entry.
- No public ADB, shared folder, or guest NIC on the default interactive path.
- Apple Silicon cannot boot the x86_64 Phone image. Use the ARM64 guest.
- ARM64 first boot on TCG is slow. Native AArch64 KVM is the supported fast path.
- Host unit tests do not prove Home, GPS, or Files performance.

## License

Apache License 2.0 for Gawai source. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
Android images keep their own licenses and are not redistributed here.
