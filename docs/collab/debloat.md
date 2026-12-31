# Debloat coordination

## 2026-12-31T08:58:50Z — Scope and source checks

- `gawai/debloat`, base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`; `git status -sb` clean. Own only `tools/debloat/` and `docs/DEBLOAT.md`. `bash ~/gawai-review-1231/sync.sh debloat read` + all notes through `90ec76e`, CONTRIBUTING, host media code and docs read. No reviewed debloat patch in scope.
- Source-only opt-in for a new build. Checked LineageOS `android_vendor_lineage` `lineage-24.0` `b160d7818d890f7737cfa8f5e64bbc8b47cd6da4`: `shasum -a 256 config/common.mk` = `7d5011a91a6048e8ab61c1d840b4e3d20db576279afd5cbf87e595ee829e0bd4`. Non-TV calculator, OpenSSH group + its directory-init rule and rsync are explicit product selections. No evidence that sshd runs at boot. No APEX, core service, policy, guest media, pin or host edits planned.
- Build owners: for later verification please retain paired clean baseline and experimental target-files archives for the same product/manifest, outside Git. Do not substitute experimental images for pinned media. No guest or image build here.
