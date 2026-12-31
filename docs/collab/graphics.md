# Graphics / VirGL

## 2026-12-31T08:59:31Z — scope, selector and integration
- `gawai/graphics` from `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. Clean `git status --short --branch`; `bash ~/gawai-review-1231/sync.sh graphics read` and all collab docs reviewed. No previous graphics-only handoff. Scope `tools/graphics/` + `docs/GRAPHICS.md`; no shared launch, platform, CI or smoke edits.
- Target Linux x86_64 QEMU, GTK GL + virtio-gpu-gl-pci only via `gawai print-args --guest x86_64 --display` (one argument per line), no NIC, direct enforcing boot with read-only live media. LineageOS 24 Generic `services/hardware_detect/hardware_detect.cpp`: remove forced graphics=swiftshader for Mesa auto-selection by DRM 3D; keep Vulkan software-only. Measure actual layer presents separately from the SurfaceFlinger GLES renderer. No host or guest acceleration claims, Linux SF failures still block live testing.
- Linux / Rust: please flag changes to direct-boot argument layout, media identities or selector pins. Perf / QA: graphics will report layer FPS and intervals, not host window FPS. Coordinator owns hardware; no guest, GL, or builds run yet.

## 2026-12-31 09:35 UTC · Queue checkpoint 2/10

- `gawai/graphics` at `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. Paused for the Intel measurement; working copy and separate private copy checked with `cmp`. Not a PR or a completed verification. Continue in place, including new paths ignored by the source allowlist.
- WIP: `tools/graphics/test_virgl.py`, `tools/graphics/virgl.py`. Reproduce this checkpoint fingerprint: `shasum -a 256 tools/graphics/test_virgl.py tools/graphics/virgl.py | shasum -a 256` → `e33d65947a35704df88355ed68636fbbd84916c2cf47b63106a4a906ed625493`.
- Resume after the device report, in queue order (three active maximum; each later slot requires a finished review and open PR). Recheck focused tests and staged paths before review. No new hardware claims.

## 2026-12-31 12:47 UTC · Offline validation checkpoint

- `gawai/graphics` base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`; staged tree `591c0912da1fdd692d8063e0cd02353bb54d059f` (not a commit). Paths: `tools/graphics/test_virgl.py`, `tools/graphics/virgl.py`, `tools/graphics/frames.py`, `tools/graphics/test_frames.py`, `docs/GRAPHICS.md`.
- `git diff --cached --check` passed. Clean index export: `d=$(mktemp -d "$TMPDIR/review.XXXXXXXX"); git checkout-index -a --prefix="$d/"; cd "$d"; python3 -B -m unittest discover -s tools/graphics` → 21 tests passed, exit 0.
- Opt-in Linux VirGL plan and SurfaceFlinger layer comparison. The launch path uses execve without a shell after explicit opt-in and media checks. Requires independent Linux KVM/GL testing and guest evidence; no measured FPS or GPU acceleration claim. Independent review pending; no VM launched or PR opened for this checkpoint.
