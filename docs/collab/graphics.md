# Graphics / VirGL

## 2026-12-31T08:59:31Z — scope, selector and integration
- `gawai/graphics` from `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. Clean `git status --short --branch`; `bash ~/gawai-review-1231/sync.sh graphics read` and all collab docs reviewed. No previous graphics-only handoff. Scope `tools/graphics/` + `docs/GRAPHICS.md`; no shared launch, platform, CI or smoke edits.
- Target Linux x86_64 QEMU, GTK GL + virtio-gpu-gl-pci only via `gawai print-args --guest x86_64 --display` (one argument per line), no NIC, direct enforcing boot with read-only live media. LineageOS 24 Generic `services/hardware_detect/hardware_detect.cpp`: remove forced graphics=swiftshader for Mesa auto-selection by DRM 3D; keep Vulkan software-only. Measure actual layer presents separately from the SurfaceFlinger GLES renderer. No host or guest acceleration claims, Linux SF failures still block live testing.
- Linux / Rust: please flag changes to direct-boot argument layout, media identities or selector pins. Perf / QA: graphics will report layer FPS and intervals, not host window FPS. Coordinator owns hardware; no guest, GL, or builds run yet.
