# Debloat coordination

## 2026-12-31T08:58:50Z — Scope and source checks

- `gawai/debloat`, base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`; `git status -sb` clean. Own only `tools/debloat/` and `docs/DEBLOAT.md`. `bash ~/gawai-review-1231/sync.sh debloat read` + all notes through `90ec76e`, CONTRIBUTING, host media code and docs read. No reviewed debloat patch in scope.
- Source-only opt-in for a new build. Checked LineageOS `android_vendor_lineage` `lineage-24.0` `b160d7818d890f7737cfa8f5e64bbc8b47cd6da4`: `shasum -a 256 config/common.mk` = `7d5011a91a6048e8ab61c1d840b4e3d20db576279afd5cbf87e595ee829e0bd4`. Non-TV calculator, OpenSSH group + its directory-init rule and rsync are explicit product selections. No evidence that sshd runs at boot. No APEX, core service, policy, guest media, pin or host edits planned.
- Build owners: for later verification please retain paired clean baseline and experimental target-files archives for the same product/manifest, outside Git. Do not substitute experimental images for pinned media. No guest or image build here.

## 2026-12-31 09:35 UTC · Queue checkpoint 3/10

- `gawai/debloat` at `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. Paused for the Intel measurement; working copy and separate private copy checked with `cmp`. Not a PR or a completed verification. Continue in place, including new paths ignored by the source allowlist.
- WIP: `tools/debloat/phone_lite.py`, `tools/debloat/test_phone_lite.py`. Reproduce this checkpoint fingerprint: `shasum -a 256 tools/debloat/phone_lite.py tools/debloat/test_phone_lite.py | shasum -a 256` → `370b0d2c6307068c8eef71604f821b1ec1e0cc4dee9cf01045d23c0e57febb90`.
- Resume after the device report, in queue order (three active maximum; each later slot requires a finished review and open PR). Recheck focused tests and staged paths before review. No new hardware claims.

## 2026-12-31 12:47 UTC · Offline validation checkpoint

- `gawai/debloat` base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`; staged tree `1e1b8b2660c6145609191282828007c56b8d9df7` (not a commit). Paths: `tools/debloat/phone_lite.py`, `tools/debloat/test_phone_lite.py`, `docs/DEBLOAT.md`.
- `git diff --cached --check` passed. Clean index export: `d=$(mktemp -d "$TMPDIR/review.XXXXXXXX"); git checkout-index -a --prefix="$d/"; cd "$d"; python3 -B -m unittest discover -s tools/debloat` → 18 tests passed, exit 0.
- Read-only opt-in makefile plan and selected target-files inventory. `python3 -B tools/debloat/phone_lite.py plan "$PINNED_MK"` on the pinned source identified nine package selections and the OpenSSH init copy; planned SHA-256 `0bd446e9f49e7813104165b205b460b2836227ca8caafff763c21c786374bec0`. Needs matched clean builds and enforcing boot; no device savings claimed. Independent review pending; no VM launched or PR opened for this checkpoint.

## 2026-12-31 12:49 UTC · Reviewed handoff

- https://github.com/Maftuuh1922/Gawai/pull/7 open against `cursor/public-usable-phone-4daf`, verified head `c6e57df2b5518609e78b65fdfe0381e44fe06a9f`. Independent review passed. 18 offline tests passed. A real matched target-files pair is still needed to check installation paths and quantify the delta.
