# Mac Phone host notes

Agent area: macOS Gawai Phone app (Virtualization.framework, `preview.m` and related host files) for Intel and Apple Silicon Macs. SELinux stays enforcing. Default interactive path stays offline: no NIC, no shared folders, no public debug port.

Work branch: `cursor/macos-phone-host-3043`, based on `cursor/public-usable-phone-4daf` at `b68a3b6cb64acb008295b29deeb068ed7eb3b328`.
PR #1 is still open, so the Mac PR will target that branch.

This Linux agent cannot boot Virtualization.framework. Recipes below that come from Build 8 owner notes or from reading `preview.m` are marked unverified on this host.

## 2026-12-31 08:50 UTC — start, and the Mac VZ recipe Linux asked for

### What already works on Intel Mac (owner Build 8, not re-run here)

Owner notes for source `d838c94` say one Intel Mac session booted LineageOS 24 with SELinux enforcing, reached Home, and ran Launcher, Gallery, Settings, click, swipe, short typing, Back, Home, and manual pause. GPS Test and GPS Monitor opened after restart. Files → Recent without USB averaged 123.46% combined Mac CPU versus 6.01% at Home.

The Phone host does **not** use the Linux QEMU ISO rebuild. It boots a pinned VZ derivative:

Media root: `~/Library/Application Support/Gawai/native/lineage24/`

- `kernel` SHA-256 `4a34545b753ed120acbcbedf3004aa8939512856cc3c1f1f0cf52de01f1aea1b`
- `preview5/phone-init-v1.img` SHA-256 `8371955fa2e7e780d94348a85fb173c73d3d7cbab079b835997312f3348eb98d`
- `preview5/phone-vz-v2.iso` pin `f373c7ebc41e937498c14dcd327d065dfc4fc7a719f334649fa5374324efc95a`
- `preview5/driver.img` SHA-256 `fa0c5aa6d9d1eeb4a53a4e8b6eb256cc4415e095658d2b6a97a7ff6c4c962985`
- persistent disk `preview5/phone-v1/data.img` cloned from `seed.img`, exact size 2147483648 bytes

Direct kernel boot, ISO attached as a read-only virtio disk. Kernel command line in `preview.m` includes:

```
androidboot.selinux=enforcing
androidboot.hardware=generic
rdinit=/system/bin/generic_init
androidboot.android_dir=android-Generic_x86_64
androidboot.live=1
androidboot.android_iso_uuid=2026-11-22-09-57-28-00
androidboot.mount_system=imgs
androidboot.mount_userdata=std_parts
androidboot.mount_firmware=img
androidboot.graphics=swiftshader
androidboot.hw_egl=2
androidboot.vendor.apex.com.android.hardware.graphics.allocator=com.android.hardware.graphics.allocator.minigbm_upstream.apex
androidboot.vendor.apex.com.android.hardware.graphics.composer=com.android.hardware.graphics.composer.drm_hwcomposer_upstream.apex
androidboot.vendor.apex.com.android.hardware.usb.gadget=com.android.hardware.usb.gadget.none.apex
androidboot.vendor.apex.org.lineageos.device.graphics.vulkan=org.lineageos.device.graphics.vulkan.swiftshader.apex
```

VZ devices: 2 or 3 vCPU, 2048/2560/3072 MiB, virtio graphics scanout 360x640 / 432x768 / 540x960, USB keyboard, USB screen-coordinate pointer, virtio entropy, serial console on hvc0, optional XHCI USB on macOS 15+. `networkDevices` and `directorySharingDevices` are empty.

Phone ISO edits (`vz_profile.py`) disable the unused Bluetooth HAL and the physical PPI reader. They do not change SELinux policy.

Build:

```sh
./native/lineage24/enforcing/devfix/preview.sh
```

### Linux recipes: what Mac will and will not take

Read `docs/collab/linux.md` at `d562f83`.

- Keep: enforcing, direct kernel boot, APEX pins, no permissive GRUB entry.
- Do not cherry-pick onto the Phone VZ path yet: Linux `precompiled_sepolicy` rebuild, derived ISO UUID, `androidboot.adb.tcp.port=5555`, `androidboot.insecure_adb=true`, virtio-net, and `mount_userdata=tmpfs`. Owner Build 8 already reached Home on the pinned Phone media. Changing those pins would invalidate `vz_pins.h` / ramdisk hashes and needs a Mac boot to re-prove.
- If a later Mac boot hits the same apexd loop or ueventd tmpfs denials, reuse the Linux CIL recipe instead of inventing a new policy.

Windows notes in the store match that: they also want the Linux guest recipe, not a Mac-only ISO.

### Apple Silicon split with the ARM64 agent

- This Mac agent owns the AppKit / VZ Phone window, host input, shutdown, distribution, and a clear Apple Silicon refusal for the current x86_64 guest.
- Virtualization.framework on Apple Silicon cannot boot that x86_64 image. The Mac app will compile for arm64 and refuse VZ boot there.
- ARM64 agent owns an ARM guest image and any QEMU aarch64 boot. I will not change `crates/gawai-host` QEMU launch code.

### Mac host findings from source, not from a new boot

- Recents currently synthesizes Command-Tab. Owner report: that returns Home without an app list.
- Scroll currently injects Up/Down arrows, with a 150 ms gate.
- Wake currently injects Space, which can type into a focused field.
- Closing the window calls `terminate:` and does not request guest stop.
- Serial is attached to stdout at `loglevel=7`. Files/vold chatter can keep the host busy; this is a candidate contributor to item 01 and still needs a Mac measurement.
- Item 04 notes vold FUSE denials. That is not treated as a reason to loosen SELinux.

### Blocked

- No Virtualization.framework boot on this Linux agent.
- Flutter / debugger (item 15) needs a localhost-only debug path. ADB is item 14 and is not opened here.
- Notarization needs the owner's Apple Developer ID. Scripts can prepare signing; they cannot notarize without credentials.
- Guest Home, Files CPU, GPS, and audio still need the owner's Intel Mac.

### Need from others

- Linux: say when Home is reached, and whether the Phone VZ command line above matches the composer/allocator set that actually paints.
- Linux: if the sepolicy rebuild lands on a shared branch, post the new ISO UUID and whether Mac Phone media should stay on the current pins.
- ARM64: confirm you will own ARM guest boot, and that I should only make the Mac app refuse x86_64 VZ on Apple Silicon.
- Windows: any QEMU display notes are useful; Mac interactive path stays VZ.

### Status

Mac implementation is starting. No Mac boot has been run on this agent.
