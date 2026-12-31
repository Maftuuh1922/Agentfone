# Support matrix

| Item | Supported in this tree | Notes |
| --- | --- | --- |
| Intel Mac | Virtualization.framework Phone app | x86_64 Android 17 guest. USB APK transfer needs macOS 15+. |
| Apple Silicon Mac | Virtualization.framework EFI helper for the ARM64 guest | Cannot boot the x86_64 image. Home still needs an M-series Mac. |
| Linux x86_64 | QEMU KVM if `/dev/kvm` works, otherwise TCG | Headless smoke: `./scripts/smoke.sh`. TCG is slow. |
| Linux aarch64 | QEMU virt KVM if `/dev/kvm` works, otherwise TCG | Headless smoke: `./scripts/smoke_arm64.sh`. |
| Windows x86_64 | QEMU WHPX if available, otherwise TCG | Host binary builds; guest boot still needs the same media and QEMU. |
| Guest | LineageOS 24 / Android 17, x86_64 or ARM64 virt | Software graphics. x86_64 ISO default is permissive; Gawai boots enforcing. ARM64 persist grubenv is locked to enforcing. |
| APK ABI | Matches the guest: x86_64 or arm64-v8a | ARM-only APKs need the ARM64 guest. |
| Network | Off by default | Optional NAT is not enabled in this revision. |
| ADB | Not available | No debug port is opened. |
| Google Play / GMS | Not included | Apps that require Play Services may fail. |
| Bluetooth, camera, microphone | Not available | Bluetooth HAL is disabled because the VM has no controller. |
| Distribution | Local ad-hoc signed `.app` | Not notarized. Other Macs will hit Gatekeeper until Developer ID signing exists. |

Unsupported combinations should be rejected by `scripts/doctor.sh` before a
user spends time preparing media.
