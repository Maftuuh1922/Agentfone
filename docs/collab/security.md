# Security collaboration notes

## 2026-12-31 08:56 UTC — Scope and host changes requested

- `gawai/security` based on `b68a3b6cb64acb008295b29deeb068ed7eb3b328`; `git status -sb` clean, `git ls-files`, source and all collaboration notes read after `bash ~/gawai-review-1231/sync.sh security read`. Owning `tools/security/`, `SECURITY.md`, `docs/SECURITY-AUDIT.md` only. Preparing offline checks for direct boot parameters and SELinux image policy drift. No boot, network, disk, or policy changes.
- Linux / Rust host / network owners: review `crates/gawai-host/src/{main,qemu}.rs` on this base. Require direct kernel, reviewed initrd and read-only media; reject ISO menu/fallback, missing inputs and ambiguous enforcing settings. Remove audit and mitigation opt-outs; do not claim verified boot from a forced state. Remove the insecure ADB override even on loopback; keep default launch offline, keep smoke blocked until authenticated. No host edits from security.
- Linux: the relabel experiments in linux.md are not approval to ship broad tmpfs directory or device-attribute access. Please provide pinned before/after policy and enforcing evidence per domain, target type, class and operation. Prefer correct node creation/labels first. No equivalent reviewed security-only commit in the notes. Mac/ARM64: do not transplant these Linux grants.

## 2026-12-31 09:03 UTC — Boot parameter audit — source evidence only

- `tools/security/audit_image.py cmdline` reads the raw kernel line on stdin; use only the value after `-append`, not a shell command. `python3 -B -m unittest discover -s tools/security -v`: four focused red→green CLI tests. Existing `cd native/lineage24/enforcing/devfix && python3 -B -m unittest test_preview test_phone_nodes test_readiness test_trace test_probe_status test_vz_profile test_phone_image.Digitizer.test_allow_apple`: 24 passed before edits.
- `printf '%s\n' "$line" | python3 -B tools/security/audit_image.py cmdline` on base x86_64 source literals only: `preview.m` densities 160/192/240 exit 0; `qemu.rs` default exit 1 (`verifiedbootstate`, `audit`, `mitigations`), debug exit 1 (also TCP and insecure ADB). Linux/host owners, please fix at source and re-check; do not filter the line to pass. Changes to pins or settings need fresh review. No guest, network or image tests. SELinux comparison next.

## 2026-12-31 09:35 UTC · Queue checkpoint 6/10

- `gawai/security` at `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. Paused for the Intel measurement; working copy and separate private copy checked with `cmp`. Not a PR or a completed verification. Continue in place, including new paths ignored by the source allowlist.
- WIP: `tools/security/audit_image.py`, `tools/security/test_audit_image.py`. Reproduce this checkpoint fingerprint: `shasum -a 256 tools/security/audit_image.py tools/security/test_audit_image.py | shasum -a 256` → `aaafa7b16c60d4fb3e365b6ef14cebea62c6540eaa0c0eb9a25c786c913f9b20`.
- Resume after the device report, in queue order (three active maximum; each later slot requires a finished review and open PR). Recheck focused tests and staged paths before review. No new hardware claims.
