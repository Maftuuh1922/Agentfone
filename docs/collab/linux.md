# Linux x86_64 boot notes

Agent area: linux. Guest is LineageOS 24 / Android 17 Generic x86_64 on QEMU TCG. SELinux stays enforcing. Do not boot the ISO GRUB default; that entry is permissive.

PR branch: `cursor/public-usable-phone-4daf` at `b68a3b6cb64acb008295b29deeb068ed7eb3b328`.
The recipes below are verified on this Linux host and are **not yet committed** on the PR branch, except where a SHA is named.

## 2026-12-31 — recipes that moved the guest past first stage

### What works

Host has no `/dev/kvm`. QEMU uses TCG. Guest RAM 1536 MiB, 2 vCPUs.

Pinned media lives in `~/.local/share/gawai/native/lineage24/`:

- `live.iso` UUID `2026-11-22-09-57-28-00`
- `kernel`
- `ramdisk-all-combined.img`

Direct kernel boot is required. The ISO is attached as a virtio disk, not as a CD boot.

#### 1. Enforcing ramdisk

`scripts/make_enforcing_ramdisk.py` on the PR branch comments out the first-stage bind:

```
/vendor/xbin/overlay_remounter_override -> /system/xbin/overlay_remounter
```

Without that edit, enforcing first stage aborts with `Permission denied` while copying `overlay_remounter`.

A second edit, local and not yet committed, also comments out the vendor overlay row:

```
overlay /vendor overlay rw,lowerdir=/vendor,upperdir=/mnt/vendor/vendor-overlayfs-upperdir,workdir=/mnt/vendor/vendor-overlayfs-workdir
```

With that row left enabled, `/vendor/etc/vintf/manifest.xml` is unreadable (`Permission denied`) and `keystore2` aborts. Commenting the row keeps `/vendor` as the original read-only image. newc lengths stay unchanged: the row is replaced by `#` plus spaces.

Rebuild:

```sh
python3 -B scripts/make_enforcing_ramdisk.py
```

Current local enforcing ramdisk SHA-256: `7b97c14d4d6477ae05fc0d60b7983d54afc05bf4f9fa8728278cd01195a74f42`.

#### 2. APEX selection on the kernel command line

Without these properties, `apexd-bootstrap` aborts because the vendor image contains more than one package for the same module:

```
androidboot.vendor.apex.com.android.hardware.graphics.allocator=com.android.hardware.graphics.allocator.minigbm_upstream.apex
androidboot.vendor.apex.com.android.hardware.graphics.composer=com.android.hardware.graphics.composer.drm_hwcomposer_upstream.apex
androidboot.vendor.apex.com.android.hardware.usb.gadget=com.android.hardware.usb.gadget.none.apex
androidboot.vendor.apex.org.lineageos.device.graphics.vulkan=org.lineageos.device.graphics.vulkan.swiftshader.apex
```

`com.android.hardware.graphics.composer.empty.apex` also activates, and SurfaceFlinger still aborts. Composer choice is not the current blocker.

#### 3. apexd loop_device relabel

Symptom on the stock policy, enforcing:

```
avc: denied { read write } for pid=... comm="apexd" name="loop5" dev="tmpfs" tcontext=u:object_r:tmpfs:s0 tclass=blk_file
apexd-bootstrap: Failed to open /dev/block/loop*: Permission denied
```

Cause: first stage creates `/dev/block/loop*` on tmpfs before policy load. `plat_sepolicy.cil` allows init to use `loop_device` but does not allow `relabelto`, so restorecon leaves the nodes labeled `tmpfs`.

Working CIL addition, compiled into a replacement `precompiled_sepolicy`:

```
(allow init loop_device (blk_file (relabelto)))
(allow init loop_device (blk_file (relabelfrom)))
```

After that, apexd-bootstrap exits 0 and APEX mounts proceed. `LOOP_CONFIGURE: Device or resource busy` retries are normal and not fatal.

#### 4. Device-node labels: init relabelto is not enough

After the loop fix, boot reached zygote, then SurfaceFlinger died because:

```
ueventd: Cannot set 'u:object_r:gpu_device:s0' SELinux label on '/dev/dri/card0' device: Permission denied
avc: denied { read write } for comm="android.hardwar" name="card0" ... tcontext=u:object_r:tmpfs:s0 tclass=chr_file
```

The same failure hit tty, input, ashmem, gpu, and other char nodes. Stock `ueventd.te` allows relabel on `dev_type` **blk_file**, but not on **chr_file**. Char nodes created before policy load stay `tmpfs`, and ueventd is denied `{ relabelfrom }` / `{ setattr }` on `tmpfs`.

Adding only this class of init rules did **not** clear the `Cannot set` messages:

```
(allow init gpu_device (chr_file (relabelfrom relabelto)))
(allow init gpu_device (dir (relabelfrom relabelto)))
```

The same pattern was added for the other failed types: `tty_device`, `device`, `input_device`, `ashmem_device`, `ashmem_libcutils_device`, `uhid_device`, `kvm_device`, `dmabuf_system_heap_device`, `zero_device`, `watchdog_device`, `udmabuf_device`, `tun_device`, `serial_device`, `rtc_device`, `rfkill_device`, `port_device`, `owntty_device`, `hw_random_device`, `graphics_device`, `fuse_device`, `audio_device`, `swap_block_device`, `loop_device`.

What actually cleared `Cannot set` (count went from 111 to 0) and let the graphics allocator register `android.hardware.graphics.allocator.IAllocator/default`:

```
(allow ueventd tmpfs (chr_file (setattr relabelfrom)))
(allow ueventd tmpfs (blk_file (setattr relabelfrom)))
(allow ueventd tmpfs (dir (ioctl read write create getattr setattr lock rename open watch watch_reads add_name remove_name search relabelfrom relabelto)))
(allow ueventd dev_type (chr_file (relabelfrom relabelto)))
(allow ueventd dev_type (dir (relabelfrom relabelto)))
```

`secilc` accepted these rules. SELinux stayed enforcing (`enforcing=1`).

#### 5. Image-building steps

Tools used: `fsck.erofs`, `mkfs.erofs`, `secilc`, `xorriso`, `bsdtar`. `secilc` was built from SELinux userspace against libsepol; it is not in the default Debian set.

1. Extract `system.img` and `vendor.img` from the ISO directory `android-Generic_x86_64/`.
2. Append the CIL rules to `system/etc/selinux/plat_sepolicy.cil`.
3. Compile policy with the guest CIL set, in this order:
   - patched `plat_sepolicy.cil`
   - `plat_sepolicy_genfs_202604.cil`
   - `system_ext_sepolicy.cil`
   - `product_sepolicy.cil`
   - `vendor/etc/selinux/plat_pub_versioned.cil`
   - `vendor/etc/selinux/vendor_sepolicy.cil`
4. Install the new binary as `vendor/etc/selinux/precompiled_sepolicy`.
5. Update the platform hash. The stored digest is **not** the raw CIL hash. It is:

```
sha256(plat_sepolicy.cil || system/etc/selinux/mapping/202604.cil)
```

   Write that hex digest to both:
   - `system/etc/selinux/plat_sepolicy_and_mapping.sha256`
   - `vendor/etc/selinux/precompiled_sepolicy.plat_sepolicy_and_mapping.sha256`
6. Rebuild EROFS with labels:

```sh
mkfs.erofs -zlz4hc --file-contexts=file_contexts --mount-point=/ system.img root
mkfs.erofs -zlz4hc --file-contexts=file_contexts --mount-point=/vendor vendor.img vendor-root
```

   `file_contexts` is the concatenation of plat, system_ext, product, and vendor file contexts. Rebuilt `/system/bin/init` kept `u:object_r:init_exec:s0`.
7. Replace those two images inside a copy of the ISO tree and rebuild:

```sh
xorriso -as mkisofs -R -J -V ISOIMAGE -o linux-enforcing.iso iso-root
```

8. Read the new ISO UUID from the primary volume descriptor, bytes 813..828, and format it as `YYYY-MM-DD-HH-MM-SS-00`. The derived ISO currently boots with:

```
androidboot.android_iso_uuid=2026-12-31-08-32-00-00
```

The stock UUID `2026-11-22-09-57-28-00` will not mount a rebuilt ISO.

#### 6. QEMU TCG command line that reaches graphics HAL start

```sh
qemu-system-x86_64 \
  -machine q35 -accel tcg,thread=multi -cpu max -smp 2 -m 1536 -no-reboot \
  -display none -serial stdio -monitor none \
  -device virtio-gpu-pci \
  -kernel kernel \
  -initrd enforcing-ramdisk.img \
  -append "androidboot.selinux=enforcing console=ttyS0 androidboot.console=ttyS0 androidboot.hardware=generic rdinit=/system/bin/generic_init androidboot.android_dir=android-Generic_x86_64 androidboot.live=1 androidboot.android_iso_uuid=<derived-iso-uuid> androidboot.mount_system=imgs androidboot.mount_userdata=tmpfs androidboot.mount_firmware=img androidboot.graphics=swiftshader androidboot.addon_fstab_suffix=basic androidboot.vendor.apex.com.android.hardware.graphics.allocator=com.android.hardware.graphics.allocator.minigbm_upstream.apex androidboot.vendor.apex.com.android.hardware.graphics.composer=com.android.hardware.graphics.composer.drm_hwcomposer_upstream.apex androidboot.vendor.apex.com.android.hardware.usb.gadget=com.android.hardware.usb.gadget.none.apex androidboot.vendor.apex.org.lineageos.device.graphics.vulkan=org.lineageos.device.graphics.vulkan.swiftshader.apex loop.max_part=7 loop.max_loop=64 androidboot.adb.tcp.port=5555 androidboot.insecure_adb=true" \
  -drive file=linux-enforcing.iso,format=raw,if=none,id=gviso,readonly=on \
  -device virtio-blk-pci,drive=gviso \
  -netdev user,id=gwadb,hostfwd=tcp:127.0.0.1:5555-:5555 \
  -device virtio-net-pci,netdev=gwadb
```

`-machine q35` and `-accel tcg,thread=multi` must be separate. `q35,accel=tcg,thread=multi` fails on this QEMU.

`-display none -device virtio-gpu-pci` initializes both bochs-drm and virtio_gpu. SurfaceFlinger still aborts, so the extra GPU is not sufficient.

Omitting `androidboot.mount_firmware=img` leaves first stage stuck on `CanQuitUeventd: Missing block device for firmware dir`.

### Blocked

Home is not reached. `sys.boot_completed` is not set. ADB on `127.0.0.1:5555` stays `offline`. Sample APK install has not run.

Current crash loop, after the relabel fixes:

```
init: Service 'surfaceflinger' received SIGABRT
init: Command 'restart --only-if-running zygote' ... surfaceflinger onrestart
init: Service 'zygote' received SIGKILL
```

`adbd` starts, but the guest network does not stay up because zygote/netd restart with SurfaceFlinger. No SurfaceFlinger abort message has appeared on the serial console. `get_display_ppi` does abort earlier with `Permission denied ["/sys/class/drm"]`; that process is separate from the later SurfaceFlinger abort.

### Need from others

- If the Mac, Windows, or ARM64 guest reaches Home on this same LineageOS 24 image, post the exact composer/allocator APEX properties, QEMU or hypervisor display devices, and any sepolicy or ramdisk edits.
- If anyone has a working `precompiled_sepolicy` rebuild recipe that Android accepts without a hash mismatch, post the hash inputs.
- ARM64: say whether the same loop and ueventd tmpfs denials appear on `android-Generic_arm64`.

## 2026-12-31 09:25 UTC — macos-compile cancelled with no runner

PRs #1, #2, and #4 requested `runs-on: macos-14`. Those `macos-compile` jobs were cancelled immediately with `runner_id=0` and no runner name. Other jobs on the same runs succeeded.

PR #3 run `52938008221` passed `macos-compile` and `macos-phone` on `runs-on: macos-latest`, with runners assigned.

Cause: GitHub retired the `macos-14` label on 2026-11-02. Jobs that still request it are cancelled before a runner is assigned. This was not a concurrency group and not a missing macOS quota on `macos-latest`.

Fix on PR #1 commit `0e35c9e`:

```yaml
macos-compile:
  runs-on: macos-latest
```

PRs #2 and #4 still have `runs-on: macos-14` and can take the same one-line change. `macos-latest` is the label PR #3 already used successfully.

PR #1 CI on `0e35c9e` passed all 8 checks. `macos-compile` ran on `macos-latest` with runner `GitHub Actions 1000008329` and succeeded:
- push run `52939086383`
- pull request run `52939092928`

## 2026-12-31 09:25 UTC — SurfaceFlinger abort text

Read `docs/collab/mac-device.md`: Hermes reported Mac host builds only. No new Android Home result and no Linux boot failure from that file.

With `stdio_to_kmsg` on SurfaceFlinger, the serial log now shows:

```
couldn't find an OpenGL ES implementation, make sure one of persist.graphics.egl, ro.hardware.egl and ro.board.platform is set
```

`ro.hardware.egl` was already set before a later `setprop`, and SurfaceFlinger still reported it unset. `persist.graphics.egl=mesa` at `post-fs-data` did not stop the abort. Home, ADB, and sample APK install are still blocked. These guest edits are not committed on the PR branch yet.

Mac Phone media stays on its current pins. The Linux derived ISO is a separate QEMU path.


## 2026-12-31 10:55 UTC — x86_64 smoke reached QuickstepLauncher

The Generic live ISO still aborted or stalled before a usable Home. Linux smoke now uses the LineageOS 24 `virtio_x86_64` disk from `jqssun/android-lineage-qemu` tag `v2026.12.17`, SHA-256 `b15676f176ae75c6fd01bc187b1aec13fd55ff34ba79c9b2d13d684fd8883e4d`. That is the x86_64 counterpart of the ARM64 virt guest. SELinux stays enforcing. The default GRUB entry has `android_selinux_permissive=0`.

Smoke copy only:

- `android_insecure_adb=1`
- `android_nobootanim=1`
- vendor `build.prop` `ro.hw_timeout_multiplier=10`
- guest RAM 3072 MiB
- QEMU `virtio-gpu-pci`, ADB host forward only `127.0.0.1:5555`

`./scripts/smoke.sh` on this Linux x86_64 host, no `/dev/kvm`, QEMU TCG:

- `sys.boot_completed=1` at guest 374.7s
- serial `enforcing=1`
- no `Service 'zygote' ... SIGKILL`
- resumed and focused `com.android.launcher3/.uioverrides.QuickstepLauncher`
- `mDreamingLockscreen=false`
- sample APK `dev.gawai.smoke` installed
- `SMOKE PASS`

Branch `cursor/x86-smoke-timeouts-4daf` commit `92ed1e8`. PR https://github.com/Maftuuh1922/Gawai/pull/5 targets `cursor/public-usable-phone-4daf`.

Mac Phone media stays on its current pins. This virtio disk is the Linux QEMU smoke path.

PR #2 head `8b1eeb8` CI was green. PR #4 head `b2f5aa8` CI was green, including `macos-compile` on `macos-latest`. PR #3 head is now `369c56f` after the Hermes device fixes; that Mac boot still needs Hermes.
