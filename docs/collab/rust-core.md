# Rust host core

## 2026-12-31 08:56 UTC — Scope and baseline

- `gawai/rust-core` from `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. Scope `crates/gawai-host/src/main.rs`, new `lib.rs` and host tests. No changes to detect.rs, qemu.rs, CI, platform or guest scripts. Read all notes after `bash ~/gawai-review-1231/sync.sh rust-core read`. Windows PR #2 is platform-owned; no prior reviewed core-only patch identified.
- `git status -sb` clean; single-job offline `cargo test --locked --offline -p gawai-host` (4 passed), `cargo clippy --locked --offline -p gawai-host --all-targets --no-deps -- -D warnings` passed. No VM or guest checks.
- Plan: typed guest and backend dispatch, preserve command names, detect keys, print-args line framing, defaults, smoke --guest and Mac app handoff. Reject malformed options before probing. Linux/Windows: please coordinate host changes to the existing plan signature or launch fields. Maintain loopback-only opt-in --adb without insecure authentication overrides; requires guest-side authentication verification by platform owners. Use direct enforcing boot only. No ADB, graphics or hardware claims.
