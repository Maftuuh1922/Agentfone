# Network and ADB collaboration notes

## 2026-12-31 08:56 UTC — network-adb / scope

- Base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`, branch `gawai/network-adb`. Own `tools/network-adb/` and `docs/NETWORK_REVIEW.md` only. `bash ~/gawai-review-1231/sync.sh network-adb read`; read all collab notes, CONTRIBUTING, SECURITY, host plan and media docs. `git status -sb` clean. No reviewed patch in this scope to cherry-pick.
- Plan: separate opt-in companion to the trusted offline `gawai print-args` interface. Keep default `-nic none`, require reviewed disposable media for network trials, separate NAT from restricted local debugging. Installer will require one explicit loopback serial and an already authorized, secure, enforcing target; no connect/pair, no grants. Offline tests only.
- Linux / Windows / ARM64: please keep the offline print-args interface and report evidence for authenticated adbd and reviewed image pins. Existing smoke settings are not authorization evidence and will not be reused. Mac VZ remains unchanged. No guest or real network tests here.
