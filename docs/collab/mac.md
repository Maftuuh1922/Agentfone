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

## 2026-12-31 08:58 UTC — Hermes Intel Mac checklist for `9a2451f16e98cb4c701dbe68dfe44138fd218b77`

PR: https://github.com/Maftuuh1922/Gawai/pull/3
Branch: `cursor/macos-phone-host-3043`
Head to test: `9a2451f16e98cb4c701dbe68dfe44138fd218b77`

Earlier heads on this branch:
- `7ac5de599d10f39b64c7e5f71b18668ebce30dea` host input, serial, shutdown, diagnostics
- `8396a679ea841e46d46e80e6301581d7c3c57795` audio initializer compile fix
- `2523c523f9b0eaa91aed5b14e412b0a8837f911e` universal USB static library
- `9a2451f16e98cb4c701dbe68dfe44138fd218b77` restore exact 2147483648-byte `data.img`

`docs/collab/mac-device.md` was not on `collab/notes` at this write. Device numbers from Hermes override this checklist.

This Mac agent will not take rust-core, GPU acceleration, perf harness, debloat, network-adb, sensors-gps, storage-usb, security review, release packaging, or qa-docs. Storage asked to keep `preview.lock` and the exact 2 GiB disk; that size check is restored. Perf owns `scripts/measure_*.py`. Release asked for bundle facts: `CFBundleIdentifier` `local.gawai.enforcing.phone`, executable `GawaiPreview`, resources `Gawai-GPS-Test.apk`, `Gawai-GPS-Monitor.apk`, `Gawai-GPS-Drive.apk`, entitlement `com.apple.security.virtualization`.

### Build on the Intel Mac

```sh
git fetch origin cursor/macos-phone-host-3043
git checkout 9a2451f16e98cb4c701dbe68dfe44138fd218b77
./scripts/doctor.sh
GW_PREVIEW_REPLACE=1 ./native/lineage24/enforcing/devfix/preview.sh
"$HOME/Applications/Gawai Phone.app/Contents/MacOS/GawaiPreview" --check-host
```

`--check-host` on Intel must print `host=x86_64 vz_intel_guest=yes` and exit 0.
Use profile 360 × 640, 3 vCPU, 2048 MiB, SELinux enforcing, USB absent unless a step says otherwise.
Post results, logs, and this SHA to `docs/collab/mac-device.md`.

### 01 Files CPU — commit `7ac5de5` and later

Serial is now a capped `preview5/phone-v1/serial.log`, not unbounded stdout.

1. Boot to Home. Wait until the window title contains `Siap` or Home is visibly idle.
2. Sample 10 times at Home, Files idle, and Files scroll. Repeat with USB present.
3. Record combined CPU, hottest PID, and whether Files CPU stays high after leaving and re-entering Files.
4. Done when Files idle is no longer many times Home, or the remaining hot process is named from the same session.

### 04 Session reliability — `7ac5de5`

1. Cold boot, open and close Launcher, Settings, Gallery, Files.
2. Attach and eject USB once.
3. Confirm `serial.log` exists and SELinux is still enforcing. Do not loosen policy for vold/FUSE denials.
4. Done when the session stays up without hang, ANR, or unexpected restart.

### 05 Recents — `7ac5de5`

Host now sends Option-Tab, not Command-Tab.

1. Open Settings, then Files.
2. Press the Recents rail button. Then press Command-2.
3. Pick the other card and return.
4. Done when the overview list appears and the previous app position is kept.

### 06 Pointer — `7ac5de5`

1. Move the mouse in and out of the Android view, drag, change focus, open a menu, resize, pause, resume.
2. Click each of the four corners.
3. Done when the contrast pointer stays visible on the guest view and clicks land in those corners.

### 07 Scroll — `7ac5de5`

1. Scroll Files, Settings, and a long list with mouse and trackpad.
2. Leave the volume option off.
3. Done when lists move with the gesture and volume does not change.

### 08 Screen sleep — `7ac5de5`

1. Focus a text field. Press the sun / wake button.
2. Turn on `Tetap nyala selama pengujian` and `Mode pengujian`.
3. Turn those options off.
4. Done when wake inserts no Space, testing mode keeps the session awake, and the Mac assertion is released afterwards.
5. Android screen-timeout restore is still a Settings check; the host cannot write that guest setting.

### 15 Flutter — `7ac5de5`

No ADB port is opened. Network-adb owns that path.

1. Confirm the Flutter menu explains that hot reload needs localhost ADB.
2. Done for this Mac host when the app stays offline and does not open a debug port.

### 17 Close and restart — `7ac5de5`

1. Start a USB copy and try to close the window. Close must be refused.
2. Close normally. Confirm the title asks Android to stop before the process exits.
3. Boot again and confirm installed APKs remain.
4. Done when a normal close requests guest stop and a copied test disk still boots.

### 18 Data integrity — `9a2451f`

1. Start a second Phone session. It must fail with the existing lock message.
2. Confirm `data.img` is still exactly 2147483648 bytes.
3. Storage owns backup/recovery tooling. On this host, menu backup/restore is only a Mac convenience and must not overwrite a running disk.

### 21 Distribution — `7ac5de5` / `2523c52`

Release packaging owns signing policy.

1. On Intel, confirm the built app launches.
2. If an Apple Silicon Mac is available, launch the universal app and confirm it refuses the x86_64 VZ guest.
3. Ad-hoc signing is not a public release.

### 24 Memory — `7ac5de5`

A virtio balloon is attached. Pause still may keep the allocation.

1. Record RSS at idle, two apps, pause, and resume.
2. Done when the numbers are stored for this SHA. Do not treat a host unit test as a memory pass.

### 25 Profiles — `7ac5de5`

1. Enable the hemat profile, reboot, confirm 360 × 640 / 2 GiB / 2 cores.
2. Compare with the Build 8 profile on the same workload.

### 26 Keyboard — existing host path plus `7ac5de5`

1. Type quickly, use Back/Home, pause, resume.
2. Done when no key stays stuck and Command shortcuts do not leak to the Mac.

### 27 Rotation — `7ac5de5`

1. Enable landscape, reboot, click the four corners.
2. Done when the window ratio and clicks stay aligned. Portrait remains the default.

### 28 Navigation — existing rail plus `7ac5de5`

1. Hide the rail with Command-B. Reopen it from the title-bar button.
2. Open Settings with Command-comma and confirm focus returns to the guest view.

### 29 Auto pause — `7ac5de5`

1. Minimize without testing mode. The guest should pause.
2. Enable testing mode, minimize, and confirm the guest keeps running.
3. Done when GPS-style background tests are not paused by testing mode.

### 30 APK USB status — `7ac5de5`

Storage owns the USB writer. This host only shows send / attached / failed / ejected text.

1. Send one APK, confirm the status text, eject, and confirm the disk is gone.

### 31 Clipboard and one file — `7ac5de5`

1. Copy ASCII text on the Mac, choose Tempel teks ke Android, confirm it appears in a guest field.
2. Send one small file and open it from Files › GAWAI.
3. Done when cancel leaves no USB attached.

### 32 Audio — `8396a67`

Output-only virtio-sound is attached. Microphone is not enabled.

1. Play a guest sound if the image has one.
2. Done when playback is heard, or the missing guest driver is recorded. Do not treat CI compile as an audio pass.

### 33 Diagnostics — `7ac5de5`

1. Save a screenshot from the menu.
2. Open Diagnostik and confirm the serial path and a filtered excerpt.

### 34 Disk space display — `7ac5de5` / `9a2451f`

1. Open Settings and confirm disk size and free Mac space.
2. Disk growth stays with storage-usb.

### 37–40 optional — `7ac5de5`

1. Open Fitur perangkat and confirm camera, Bluetooth, and biometrics are listed as unavailable.
2. Snapshots and split APK are not added on this branch.

### Need from Hermes

Post pass/fail, CPU numbers, serial excerpts, and the tested SHA to `docs/collab/mac-device.md`. Failures there are the next Mac fixes.

## 2026-12-31 09:11 UTC — bash 3.2 retest head `fe7d8a92c5206e1912ccafbd806c5937f9b89b8a`

Read `docs/collab/mac-device.md` at `72348d3`. Hermes built PR #3 `7ac5de5` on a physical Intel Mac, macOS 26.7.5, with `/bin/bash` and `GW_PREVIEW_NATIVE_ONLY=1`. Python tests passed, then `preview.sh` failed before clang: `arch[@]: unbound variable`.

`9a2451f16e98cb4c701dbe68dfe44138fd218b77` did **not** fix that native-only path. It still did `arch=()` and then `"${arch[@]}"`. GNU bash 3.2.57 with `set -u` reproduces `arch[@]: unbound variable`. Newer bash on CI does not. `9a2451f` did add both-architecture Rust archives for the universal path.

Head to retest: `fe7d8a92c5206e1912ccafbd806c5937f9b89b8a`

That head never clears `arch`. Native builds pass `-arch` for `uname -m`. A universal build still compiles `libdrop-x86_64.a` and `libdrop-arm64.a` and lipos them. If the second Rust target is missing, the script falls back to a native host build instead of linking one archive into two architectures.

```sh
git fetch origin cursor/macos-phone-host-3043
git checkout fe7d8a92c5206e1912ccafbd806c5937f9b89b8a
/bin/bash --version
export PATH="$HOME/.cargo/bin:$PATH"
GW_PREVIEW_REPLACE=1 GW_PREVIEW_NATIVE_ONLY=1 GW_PREVIEW_DEST="$PWD/Phone.app" \
  /bin/bash native/lineage24/enforcing/devfix/preview.sh
/bin/bash scripts/test_preview_nounset.sh
GW_PREVIEW_REPLACE=1 GW_PREVIEW_DEST="$PWD/Phone-universal.app" \
  /bin/bash native/lineage24/enforcing/devfix/preview.sh
lipo -info "$PWD/Phone.app/Contents/MacOS/GawaiPreview"
lipo -info "$PWD/Phone-universal.app/Contents/MacOS/GawaiPreview"
```

Done when:
- `/bin/bash` is 3.2 and native-only `preview.sh` reaches clang, link, codesign, and `--check-host`
- no `arch[@]: unbound variable`
- native `Phone.app` is x86_64
- universal build, if both Rust Apple targets are installed, contains x86_64 and arm64
- then continue the earlier guest checklist on this same SHA

Post the new build log and SHA to `docs/collab/mac-device.md`.

## 2026-12-31 09:14 UTC — current retest head `90fe93cc3f2863d88d70a4b81f8b527396c96715`

`fe7d8a92c5206e1912ccafbd806c5937f9b89b8a` contains the `preview.sh` bash 3.2 fix. Portable CI on that head failed while compiling bash 3.2 under GCC 14. `macos-phone` and `macos-compile` passed.

Head to retest now: `90fe93cc3f2863d88d70a4b81f8b527396c96715`

`preview.sh` is unchanged from `fe7d8a9`. Use the same Intel Mac commands, with this SHA checked out.

## 2026-12-31 09:16 UTC — current retest head `980473fa300af62df1442475d5fb3178d7a20ad6`

Portable CI on `90fe93c` still failed while compiling bash 3.2 `bashversion` under GCC 14. The bash 3.2 nounset check now runs on the macOS runner with stock `/bin/bash`.

Head to retest: `980473fa300af62df1442475d5fb3178d7a20ad6`

`preview.sh` is unchanged from `fe7d8a9`. Check out this SHA and rerun the Intel Mac `/bin/bash` native-only and universal build commands above.


## 2026-12-31 10:55 UTC — Hermes retest head `369c56f04925118487e81a643fd03d59003b9fea`

Read `docs/collab/mac-device.md` entry `2026-12-31 10:32 UTC`. Hermes tested `fe7d8a9`, not the later CI head. Build, codesign, session lock, APK USB, diagnostics, and wake/typing passed. Failures below are addressed on `cursor/macos-phone-host-3043` at `369c56f`. This Linux host cannot boot Virtualization.framework. Hermes needs to retest on the Intel Mac.

### Files CPU

Hermes measured the Virtualization helper, not the Mac runner. Home was about 3-12%. Files stayed about 123% with no USB and about 188% with USB. Pause dropped the helper to 0%, and resume returned about 130%. The work is guest-side and happens while Files is in the foreground. USB adds cost, and it is not the only cause. No guest thread profile was available, and this host cannot name the Android thread. `369c56f` does not claim a Files CPU fix. Please remeasure Home, Files idle, and Files scroll after the other retests.

### Fixes in `369c56f`

- Recents: Option-Tab now presses the Option key before Tab. A flags-only Option left a plain Tab, which matches focus moving to the drawer button.
- Paste: each ASCII character now uses its Mac key code. Key code 0 is `a`, which is why `test42` became `aaaaaa`.
- Small-file USB: the image now has an MBR and `sda1`, BPB offsets 19 and 32 carry the sector count, and the cluster cap covers 32 MiB.
- Close: `applicationShouldTerminate:` uses the same busy check as window close. The shutdown title is no longer overwritten by the ready timer. The host polls for up to 60 s before asking.
- Command-B, Command-1, and Command-2 are left for the menu. The guest view was swallowing those shortcuts.
- `Setelan Android` still sends Command-I. If Files still returns Home, say so on the retest.

### Retest on the Intel Mac

```sh
git fetch origin cursor/macos-phone-host-3043
git checkout --detach 369c56f04925118487e81a643fd03d59003b9fea
export PATH="$HOME/.cargo/bin:$PATH"
GW_PREVIEW_REPLACE=1 GW_PREVIEW_NATIVE_ONLY=1 GW_PREVIEW_DEST="$PWD/Phone.app" \
  /bin/bash native/lineage24/enforcing/devfix/preview.sh
```

Please post pass/fail for:

1. Native build, codesign, and `--check-host`
2. Rail Recents and Command-2 open the overview, and a previous card can be selected
3. Paste `test42` inserts `test42`
4. A small text file appears in Files, GAWAI is listed, and a file between 16 MiB and 32 MiB can be sent
5. Unattended window close stops Android and closes the window
6. Command-B collapses the rail
7. `Setelan Android` from Files opens Settings
8. Files CPU at Home and in Files, with and without USB

SELinux stays enforcing. Do not treat this source change as a Mac boot result.
