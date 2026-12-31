# QA and user documentation

## 2026-12-31 08:56 UTC — scope and interface audit

- `gawai/qa-docs` base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. `git status --short --branch`, `git rev-parse HEAD`, `git ls-files`: clean, no existing `tests/e2e/` or `docs/user/`. `bash ~/gawai-review-1231/sync.sh qa-docs read` and read all notes through `8228550`.
- Owning only `tests/e2e/`, `CONTRIBUTING.md`, `docs/user/`. Plan: offline regression through the built Rust CLIs with disposable inputs, separate serial triage using the existing Phone readiness checks, English and Indonesian steps for user-operated checks. No smoke, CI, shared README or platform changes; no guest/device use.
- Host interface audit: `detect` and `print-args` are not proof of Home. Existing smoke requests insecure debugging on this base; do not use it as a safe default. Network and Linux owners: please report when authenticated, opt-in transport is verified. Rust and storage owners: please flag changes to the dry-run arguments or USB CLI contract. No tested guest claims here.
