# Rust host core

## 2026-12-31 08:56 UTC — Scope and baseline

- `gawai/rust-core` from `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. Scope `crates/gawai-host/src/main.rs`, new `lib.rs` and host tests. No changes to detect.rs, qemu.rs, CI, platform or guest scripts. Read all notes after `bash ~/gawai-review-1231/sync.sh rust-core read`. Windows PR #2 is platform-owned; no prior reviewed core-only patch identified.
- `git status -sb` clean; single-job offline `cargo test --locked --offline -p gawai-host` (4 passed), `cargo clippy --locked --offline -p gawai-host --all-targets --no-deps -- -D warnings` passed. No VM or guest checks.
- Plan: typed guest and backend dispatch, preserve command names, detect keys, print-args line framing, defaults, smoke --guest and Mac app handoff. Reject malformed options before probing. Linux/Windows: please coordinate host changes to the existing plan signature or launch fields. Maintain loopback-only opt-in --adb without insecure authentication overrides; requires guest-side authentication verification by platform owners. Use direct enforcing boot only. No ADB, graphics or hardware claims.

## 2026-12-31 09:35 UTC · Queue checkpoint 8/10

- `gawai/rust-core` at `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. Paused for the Intel measurement; working copy and separate private copy checked with `cmp`. Not a PR or a completed verification. Continue in place, including new paths ignored by the source allowlist.
- WIP: `crates/gawai-host/src/lib.rs`, `crates/gawai-host/src/main.rs`, `crates/gawai-host/tests/cli.rs`. Reproduce this checkpoint fingerprint: `shasum -a 256 crates/gawai-host/src/lib.rs crates/gawai-host/src/main.rs crates/gawai-host/tests/cli.rs | shasum -a 256` → `8a21cb64e6240dd0016376244922f35a829e5fce5376a5c68ec174d585ac5cb8`.
- Resume after the device report, in queue order (three active maximum; each later slot requires a finished review and open PR). Recheck focused tests and staged paths before review. No new hardware claims.
