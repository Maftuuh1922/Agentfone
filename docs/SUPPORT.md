# Support matrix

| Item | Supported in this tree | Notes |
| --- | --- | --- |
| Intel Mac | Virtualization.framework Phone app | x86_64 Android 17 guest. USB APK transfer needs macOS 15+. |
| Apple Silicon Mac | Universal Phone app plus ARM64 EFI helper | The Phone app refuses x86_64 VZ on Apple Silicon. ARM64 Home/boot still needs an M-series Mac. |
| Linux x86_64 | QEMU KVM if `/dev/kvm` works, otherwise TCG | Headless smoke: `./scripts/smoke.sh`. TCG is slow. |
| Linux aarch64 | QEMU virt KVM if `/dev/kvm` works, otherwise TCG | Pinned LineageOS 24 ARM64 guest. Headless smoke: `./scripts/smoke_arm64.sh`. |
| Windows x86_64 | QEMU WHPX if Hypervisor Platform works, otherwise TCG | Install: `.\scripts\install-windows.ps1`. Smoke: `.\scripts\smoke.ps1`. QEMU is not bundled. |
| Guest | LineageOS 24 / Android 17, x86_64 or ARM64 virt | Software graphics. The x86_64 ISO default is permissive and is not used. Both Gawai paths stay enforcing; ARM64 persist grubenv is locked to enforcing. |
| APK ABI | Matches the guest: x86_64 or arm64-v8a | ARM-only APKs need the ARM64 guest. |
| Network | Off by default | Optional NAT is not enabled in this revision. |
| ADB | Not available | No debug port is opened. |
| Google Play / GMS | Not included | Apps that require Play Services may fail. |
| Bluetooth, camera, microphone | Not available | Bluetooth HAL is disabled because the VM has no controller. |
| Distribution | Universal `.app`; ad-hoc by default | Developer ID signing and notarization use `scripts/notarize-macos.sh` when the owner supplies an identity. Ad-hoc builds are not a public release. |

Unsupported combinations should be rejected by `scripts/doctor.sh` before a
user spends time preparing media.
