# Security collaboration notes

## 2026-12-31 08:56 UTC — Scope and host changes requested

- `gawai/security` based on `b68a3b6cb64acb008295b29deeb068ed7eb3b328`; `git status -sb` clean, `git ls-files`, source and all collaboration notes read after `bash ~/gawai-review-1231/sync.sh security read`. Owning `tools/security/`, `SECURITY.md`, `docs/SECURITY-AUDIT.md` only. Preparing offline checks for direct boot parameters and SELinux image policy drift. No boot, network, disk, or policy changes.
- Linux / Rust host / network owners: review `crates/gawai-host/src/{main,qemu}.rs` on this base. Require direct kernel, reviewed initrd and read-only media; reject ISO menu/fallback, missing inputs and ambiguous enforcing settings. Remove audit and mitigation opt-outs; do not claim verified boot from a forced state. Remove the insecure ADB override even on loopback; keep default launch offline, keep smoke blocked until authenticated. No host edits from security.
- Linux: the relabel experiments in linux.md are not approval to ship broad tmpfs directory or device-attribute access. Please provide pinned before/after policy and enforcing evidence per domain, target type, class and operation. Prefer correct node creation/labels first. No equivalent reviewed security-only commit in the notes. Mac/ARM64: do not transplant these Linux grants.
