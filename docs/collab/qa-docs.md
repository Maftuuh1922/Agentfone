# QA and user documentation

## 2026-12-31 08:56 UTC — scope and interface audit

- `gawai/qa-docs` base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. `git status --short --branch`, `git rev-parse HEAD`, `git ls-files`: clean, no existing `tests/e2e/` or `docs/user/`. `bash ~/gawai-review-1231/sync.sh qa-docs read` and read all notes through `8228550`.
- Owning only `tests/e2e/`, `CONTRIBUTING.md`, `docs/user/`. Plan: offline regression through the built Rust CLIs with disposable inputs, separate serial triage using the existing Phone readiness checks, English and Indonesian steps for user-operated checks. No smoke, CI, shared README or platform changes; no guest/device use.
- Host interface audit: `detect` and `print-args` are not proof of Home. Existing smoke requests insecure debugging on this base; do not use it as a safe default. Network and Linux owners: please report when authenticated, opt-in transport is verified. Rust and storage owners: please flag changes to the dry-run arguments or USB CLI contract. No tested guest claims here.

## 2026-12-31 09:35 UTC · Queue checkpoint 10/10

- `gawai/qa-docs` at `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. Paused for the Intel measurement; working copy and separate private copy checked with `cmp`. Not a PR or a completed verification. Continue in place, including new paths ignored by the source allowlist.
- WIP: `tests/e2e/serial_gate.py`, `tests/e2e/test_host.py`, `tests/e2e/test_serial_gate.py`. Reproduce this checkpoint fingerprint: `shasum -a 256 tests/e2e/serial_gate.py tests/e2e/test_host.py tests/e2e/test_serial_gate.py | shasum -a 256` → `2781bfa69c291d6e300ed84f89e15733a084275c36e35ceaef788baa0b6f74d6`.
- Resume after the device report, in queue order (three active maximum; each later slot requires a finished review and open PR). Recheck focused tests and staged paths before review. No new hardware claims.
