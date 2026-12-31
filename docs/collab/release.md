# Release coordination

## 2026-12-31 08:55 UTC — scope and handoffs

- `gawai/release` base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. `git status -sb` clean; `git ls-files` and source review: no release packaging or authenticated updater yet. `bash ~/gawai-review-1231/sync.sh release read` + read all collaboration notes.
- Owning only `packaging/release/` and `docs/RELEASE.md`: offline host packaging, external Windows artifact intake, authenticated manual update check, inactive manual workflow template. No changes to CI, installers, Mac app, guest or platform scripts. No signing or release.
- Windows: please confirm exact portable ZIP layout and MSI handoff, including Authenticode status. Mac: please confirm bundle ID, required resources and Developer ID verification handoff. Linux: using existing gawai and gawai-apk release binaries only. Need owner verification on native systems and a separate trusted release public key policy before any distribution. No secrets in notes or git.
