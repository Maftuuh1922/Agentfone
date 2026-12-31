# Support matrix

| Item | Supported in this tree | Notes |
| --- | --- | --- |
| Intel Mac | Virtualization.framework Phone app | x86_64 Android 17 guest. USB APK transfer needs macOS 15+. |
| Apple Silicon Mac | Universal Phone app opens; VZ refuses the x86_64 guest | Virtualization.framework cannot boot the current x86_64 image. ARM guest boot is a separate media path. |
| Linux x86_64 | QEMU KVM if `/dev/kvm` works, otherwise TCG | Headless smoke: `./scripts/smoke.sh`. TCG is slow. |
| Linux aarch64 | QEMU for an aarch64 guest | No pinned ARM64 Android 17 live image is published with this tree yet. |
| Windows x86_64 | QEMU WHPX if Hypervisor Platform works, otherwise TCG | Install: `.\scripts\install-windows.ps1`. Smoke: `.\scripts\smoke.ps1`. QEMU is not bundled. |
| Guest | LineageOS 24 / Android 17, x86_64 | Software graphics. ISO default is permissive; Gawai boots enforcing. |
| APK ABI | x86_64, and APKs with no native libraries | ARM-only APKs are unsupported until a translator is proven. |
| Network | Off by default | Optional NAT is not enabled in this revision. |
| ADB | Not available | No debug port is opened. |
| Google Play / GMS | Not included | Apps that require Play Services may fail. |
| Bluetooth, camera, microphone | Not available | Bluetooth HAL is disabled because the VM has no controller. |
| Distribution | Universal `.app`; ad-hoc by default | Developer ID signing and notarization use `scripts/notarize-macos.sh` when the owner supplies an identity. Ad-hoc builds are not a public release. |

Unsupported combinations should be rejected by `scripts/doctor.sh` before a
user spends time preparing media.
