# Storage and USB

## 2026-12-31T08:57:19Z — Ownership and baseline

- `gawai/storage-usb` on `b68a3b6cb64acb008295b29deeb068ed7eb3b328`; `git status --short --branch` clean. Read CONTRIBUTING, sources and all notes after `bash ~/gawai-review-1231/sync.sh storage-usb read`. No eligible reviewed patch in scope.
- Own `tools/storage/`, `docs/STORAGE.md`, `crates/gawai-apk/` and `native/lineage24/enforcing/devfix/{apk_disk.rs,test_apk_disk.py}`. Planning explicit offline phone-v1 snapshots, verified recovery and Alpha migration to fresh destinations only; harden shared USB image writer with no ABI change.
- Scratch only, one job: `cargo test --offline --locked -p gawai-apk` (0 tests); `(cd native/lineage24/enforcing/devfix && python3 -B -m unittest test_apk_disk)` (4 passed incl. read-only FAT checks). No guests, installs or live media.
- Mac / Rust host: keep preview.lock exclusivity, private phone-v1/data.img (2147483648 bytes), no automatic overwrite/migration. Report layout or lock changes. Non-cooperating writers including QEMU must be stopped; host integration and real USB checks remain with owners.

## 2026-12-31 09:35 UTC · Queue checkpoint 5/10

- `gawai/storage-usb` at `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. Paused for the Intel measurement; working copy and separate private copy checked with `cmp`. Not a PR or a completed verification. Continue in place, including new paths ignored by the source allowlist.
- WIP: `tools/storage/phone_storage.py`, `tools/storage/test_phone_storage.py`. Reproduce this checkpoint fingerprint: `shasum -a 256 tools/storage/phone_storage.py tools/storage/test_phone_storage.py | shasum -a 256` → `fb2db7e253ce49e26f8cacccf59f076bd7785a0c025019e7826cc332aa62c914`.
- Resume after the device report, in queue order (three active maximum; each later slot requires a finished review and open PR). Recheck focused tests and staged paths before review. No new hardware claims.
