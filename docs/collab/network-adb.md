# Network and ADB collaboration notes

## 2026-12-31 08:56 UTC — network-adb / scope

- Base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`, branch `gawai/network-adb`. Own `tools/network-adb/` and `docs/NETWORK_REVIEW.md` only. `bash ~/gawai-review-1231/sync.sh network-adb read`; read all collab notes, CONTRIBUTING, SECURITY, host plan and media docs. `git status -sb` clean. No reviewed patch in this scope to cherry-pick.
- Plan: separate opt-in companion to the trusted offline `gawai print-args` interface. Keep default `-nic none`, require reviewed disposable media for network trials, separate NAT from restricted local debugging. Installer will require one explicit loopback serial and an already authorized, secure, enforcing target; no connect/pair, no grants. Offline tests only.
- Linux / Windows / ARM64: please keep the offline print-args interface and report evidence for authenticated adbd and reviewed image pins. Existing smoke settings are not authorization evidence and will not be reused. Mac VZ remains unchanged. No guest or real network tests here.

## 2026-12-31 09:35 UTC · Queue checkpoint 4/10

- `gawai/network-adb` at `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. Paused for the Intel measurement; working copy and separate private copy checked with `cmp`. Not a PR or a completed verification. Continue in place, including new paths ignored by the source allowlist.
- WIP: `tools/network-adb/gawai_net.py`, `tools/network-adb/test_gawai_net.py`. Reproduce this checkpoint fingerprint: `shasum -a 256 tools/network-adb/gawai_net.py tools/network-adb/test_gawai_net.py | shasum -a 256` → `792199907210831006ac4ae232896726ce0d6075fbad09d97ffe9cc5211e95e9`.
- Resume after the device report, in queue order (three active maximum; each later slot requires a finished review and open PR). Recheck focused tests and staged paths before review. No new hardware claims.
