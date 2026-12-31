# ARM64 guest

Gawai boots LineageOS 24 / Android 17 `virtio_arm64only` on AArch64 hosts.
There is no Generic ARM64 live ISO. The x86_64 live image cannot run on
Apple Silicon Virtualization.framework.

## Pinned source

- Project: https://github.com/jqssun/android-lineage-qemu
- Tag: `v2026.12.17`
- UTM zip SHA-256: `0368b4352f31998647d48e1ddb6a907ac455fa4167751993f562070e669791a4`
- Boot image SHA-256: `60af91e7802d69d277dc53becc9f408e675f7f24c2c51e676f9954ebf9bcf445`

Gawai downloads and hash-checks these files. It does not redistribute them.
Review the upstream licenses before fetching.

```sh
python3 native/lineage24/prepare_arm64.py --download
```

Prepared files live under `$GW_MEDIA_ROOT/arm64/`:

- `vda.img` system disk
- `vdb.img` userdata disk
- `efi_vars.fd` UEFI variable store
- `kernel` and `ramdisk.img` extracted for inspection and VZ experiments

Prepare locks the live persist `grubenv` to `android_selinux_permissive=0`.
Gawai refuses a guest that would boot permissive. Headless smoke sets
`android_insecure_adb=1` only on the writable session copy so ADB can
listen on the localhost forward. The golden media stays ADB-off.

## Linux

Install `qemu-system-arm`, `qemu-efi-aarch64` or AAVMF, `qemu-utils`, and
`adb`. On AArch64 Linux, KVM is used when `/dev/kvm` is usable. Otherwise
the host warns and uses TCG.

```sh
./scripts/smoke_arm64.sh
```

Headless smoke forwards ADB only on `127.0.0.1:5555`. The default
interactive launch stays offline. After `sys.boot_completed=1`, smoke
finishes the first-boot setup wizard on the session copy, dismisses the
keyguard, and waits until `com.android.launcher3` QuickstepLauncher is the
resumed activity. `FallbackHome` is not treated as Home.

On the smoke copy only, GRUB skips boot animation and vendor `build.prop`
sets `ro.hw_timeout_multiplier=10`. That stretches framework timeouts for
TCG. It does not change SELinux.

## Apple Silicon

Virtualization.framework cannot boot the x86_64 Phone image. The prepared
ARM64 raw disks are laid out for `VZEFIBootLoader`. The Mac Phone UI stays
with the Mac agent; this tree only adds a headless helper.

```sh
./native/lineage24/arm64/vz_boot.sh --check
```

No Apple Silicon hardware was available for this change. M-series boot,
Home, and graphics remain **unverified**.

## CI

`linux-arm64` uses `ubuntu-24.04-arm` when that runner is available. The
x86_64 `linux-qemu` job still cross-checks `qemu-system-aarch64` TCG.
