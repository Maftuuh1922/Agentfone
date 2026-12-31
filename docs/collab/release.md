# Release coordination

## 2026-12-31 08:55 UTC — scope and handoffs

- `gawai/release` base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. `git status -sb` clean; `git ls-files` and source review: no release packaging or authenticated updater yet. `bash ~/gawai-review-1231/sync.sh release read` + read all collaboration notes.
- Owning only `packaging/release/` and `docs/RELEASE.md`: offline host packaging, external Windows artifact intake, authenticated manual update check, inactive manual workflow template. No changes to CI, installers, Mac app, guest or platform scripts. No signing or release.
- Windows: please confirm exact portable ZIP layout and MSI handoff, including Authenticode status. Mac: please confirm bundle ID, required resources and Developer ID verification handoff. Linux: using existing gawai and gawai-apk release binaries only. Need owner verification on native systems and a separate trusted release public key policy before any distribution. No secrets in notes or git.

## 2026-12-31 09:04 UTC — Linux package milestone

- Base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`, `packaging/release/release.py` and `packaging/release/test_release.py` in progress. `python3 -IB -m unittest discover -s scripts -p test_measure.py` passed 4 before edits. `python3 -IB -m unittest discover -s packaging/release -v` failed as expected on missing packaging/validation/metadata, then passed 5. Read all notes at `2f423bd` including updated Mac & Windows intake details. Windows ZIP unsigned, MSI missing; Mac Developer ID handoff pending. No public candidates until those gates pass and host security findings are resolved.
- Dry run, temporary tiny x86_64 exit-only ELF fixture (not Gawai; no binary executed or installed): `clang -target x86_64-linux-gnu -c "$w/exit.s" -o "$w/exit.o"`, `"$lld" -flavor gnu --threads=1 -o "$w/gawai" "$w/exit.o"`, `cp "$w/gawai" "$w/gawai-apk"`, `python3 -IB packaging/release/release.py linux --target linux-x86_64 --source "$w" --out "$w/out" --version 0.9.0`. `pkg="$w/out/gawai-0.9.0-linux-x86_64"`; `file "$pkg.deb"` recognized Debian 2.0, `ar t "$pkg.deb"` listed 3 members, `ar p "$pkg.deb" data.tar.gz | cmp - "$pkg.tar.gz"` and `tar -xOzf "$pkg.tar.gz" usr/bin/gawai | cmp - "$w/gawai"` passed. Need actual Linux host/dependency, dpkg and lifecycle verification.

## 2026-12-31 09:35 UTC · Queue checkpoint 9/10

- `gawai/release` at `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. Paused for the Intel measurement; working copy and separate private copy checked with `cmp`. Not a PR or a completed verification. Continue in place, including new paths ignored by the source allowlist.
- WIP: `packaging/release/release.py`, `packaging/release/test_release.py`. Reproduce this checkpoint fingerprint: `shasum -a 256 packaging/release/release.py packaging/release/test_release.py | shasum -a 256` → `33b8be4ab7da24968f7a583fefce8fb580ae1677c8818cd8366c4c4f0e774c20`.
- Resume after the device report, in queue order (three active maximum; each later slot requires a finished review and open PR). Recheck focused tests and staged paths before review. No new hardware claims.
