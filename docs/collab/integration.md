# Gawai integration coordination — 2026-12-31

## Coordinator snapshot

- Integration worktree: `~/Gawai-integration-merge`.
- Branch: `integration/preview-1`.
- Local head: `8f6f77282dc28f789700f2b374aae761c736e082`.
- Base: `main` at `d838c94a8da911a2f9c0cfc31c8c105ec3446895`.
- Reviewed PR heads: #1 `0e35c9eb8b7c3d3207bc36baa4f3a162d323ee97`, #2 `8b1eeb813128c6ed5f1900a93b39c86c5c593fff`, #3 `02ed11776a83122edd62b16c54fa81a6634fbb90`, #4 `b2f5aa8257e5b44749d3e427764322bc9fa872c5`, #5 `92ed1e8630eb0009e1436dc941a59778817d529a`.
- PR #5 was approved by the owner and merged into `integration/preview-1` at `747f024`.
- All 15 collaboration files were read before delegation. `mac-device.md` was re-read after `collab/notes` advanced from `2e0e885` to `374f9a506ba90739de5053229f16d3430bfe8c28`.
- No VM, QEMU boot, image download, or heavy local build was run. Local validation was limited to Git, static parsing, and lightweight checks; CI evidence is remote GitHub Actions metadata.

## Owner handoff — Mac disk safety fix

At 2026-12-31 20:00 WIB, the owner reassigned the `copyDisk:` / backup / restore / reset data-loss fix to the Mac device lab and explicitly instructed the integration coordinator not to work on it. The integration coordinator stopped and discarded its uncommitted local edits. The device lab later implemented the fix in `8f6f77282dc28f789700f2b374aae761c736e082`; PR #6 remains draft at that head.

The device-lab commit adds atomic temporary-file replacement, ordinary-copy fallback with `fsync`, safety-copy aborts, `Stopped`-only guards, backup rotation with rescue/rollback handling, and host-only failure-injection tests. Hermes may test the three menus again only on an isolated lab disk; the live Android UI actions remain unverified.

## Merge result

Recommended and applied order: **PR #1 → PR #2 → PR #3 → PR #4 → PR #5**, with the PR #3 update `02ed117` merged before PR #5.

| Step | Source head | Merge commit |
| --- | --- | --- |
| PR #1 foundation | `0e35c9eb8b7c3d3207bc36baa4f3a162d323ee97` | `688033ac2b34134a137251b48c167c19fadf4df3` |
| PR #2 Windows | `8b1eeb813128c6ed5f1900a93b39c86c5c593fff` | `734e3abe3ffd263b1db650c6f534495a079c5e30` |
| PR #3 macOS | `980473fa300af62df1442475d5fb3178d7a20ad6` | `3a7841fb80b2ce9d6e71b7b5a01e083b0f8ea660` |
| PR #4 ARM64 | `b2f5aa8257e5b44749d3e427764322bc9fa872c5` | `7de043218b2039d1044840d7d1ba28087f9870f2` |
| PR #3 update | `02ed11776a83122edd62b16c54fa81a6634fbb90` | `dbce2411c7acb54348e603e43de0398cd3cd4a4c` |
| PR #5 x86_64 virtio | `92ed1e8630eb0009e1436dc941a59778817d529a` | `747f0245a26ec8bdea4836632cbebff302030c28` |
| Mac disk-safety follow-up | `8f6f77282dc28f789700f2b374aae761c736e082` | `8f6f77282dc28f789700f2b374aae761c736e082` |

All merges used `--no-ff`. Nothing was merged into `main`.

### Conflicts found and resolved

- PR #1: none.
- PR #2: none.
- PR #3: `.gitignore` — retained both Windows and macOS allowlist additions.
- PR #4: `.gitignore` — retained Windows, macOS, and ARM64 entries.
- PR #4: `README.md` — combined universal macOS Phone, Apple Silicon ARM64 helper, Windows WHPX/TCG, and ARM64 status wording.
- PR #4: `crates/gawai-host/src/qemu.rs` — retained both the Windows path-escaping test and the ARM64 offline-default test; the auto-merged implementation was preserved.
- PR #4: `docs/SUPPORT.md` — combined Apple Silicon, Linux ARM64, Windows, guest ABI, and enforcing-SELinux rows.
- PR #4: `scripts/test.sh` — retained both `test_mac_host` and `test_prepare_arm64`.
- PR #5: `.gitignore` — retained Windows, macOS, ARM64, and x86_64 virtio entries.
- PR #5: `crates/gawai-host/src/qemu.rs` — retained ARM64 and Windows behavior, added x86_64 virtio/OVMF dispatch, and kept Windows path escaping for the new drive arguments.
- PR #5: `docs/SMOKE.md` — separated the Linux x86_64 virtio gate from the Windows live-ISO gate.
- PR #5: `scripts/install-linux.sh` — kept architecture-specific QEMU selection, added `qemu-img`, and selected the x86_64 or ARM64 media recipe.
- PR #5: `scripts/test.sh` — retained macOS/ARM64 tests and added `test_prepare_virtio_x86`.

No integration-only feature change was added during the PR merges. The later device-lab follow-up `8f6f772` addresses review finding H1 in source and host-only tests, but the live Mac UI remains unverified. Other review findings remain open; the integration branch is a draft candidate, not release approval.

## Local validation

- `git diff --check`: clean.
- `git diff --check origin/main...HEAD`: clean.
- Conflict-marker scan: none.
- Merged workflow YAML parse and duplicate-key check: passed.
- Merged workflow retains all eight jobs: `portable`, `linux-qemu`, `linux-arm64`, `linux-arm64-tcg`, `windows-build`, `windows-tcg-boot`, `macos-compile`, `macos-phone`.
- Changed paths are within the union of PRs #1–#5 plus the device-lab follow-up; `docs/collab` is unchanged on the integration branch.
- All 32 commits in `origin/main..HEAD` have author and committer `Maftuuh1922 <145763168+Maftuuh1922@users.noreply.github.com>`.
- No attribution trailers or automated-assistant text was found in those commit messages.

## Publication and integration CI

The earlier push was blocked because the GitHub token lacked `workflow` scope. After the owner refreshed authorization, `gh auth status` showed `gist`, `read:org`, `repo`, and `workflow`.

- Identity/message audit: all 32 commits passed; author/committer are exactly `Maftuuh1922 <145763168+Maftuuh1922@users.noreply.github.com>`, with no forbidden trailers or automated-assistant references.
- Push: the device lab pushed `8f6f772` without force; the integration worktree was fast-forwarded to it.
- Draft PR: [#6](https://github.com/Maftuuh1922/Gawai/pull/6), base `main`, head `8f6f77282dc28f789700f2b374aae761c736e082`.
- PR #5 is included; the PR body lists the five resolved conflicts.
- Integration CI completed for `8f6f772` at 2026-12-31 13:22 UTC. `gh pr checks 6` exited 0: all eight unique checks passed in both the push run and the pull_request run; no failed, cancelled, or pending checks remained.

| Check | Push run [52971299590](https://github.com/Maftuuh1922/Gawai/actions/runs/52971299590) | PR run [52971305607](https://github.com/Maftuuh1922/Gawai/actions/runs/52971305607) |
| --- | --- | --- |
| `portable` | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971299590/job/164007673956) | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971305607/job/164007692996) |
| `linux-qemu` | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971299590/job/164007673285) | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971305607/job/164007692500) |
| `linux-arm64` | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971299590/job/164007673955) | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971305607/job/164007692840) |
| `linux-arm64-tcg` | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971299590/job/164007673776) | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971305607/job/164007693068) |
| `windows-build` | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971299590/job/164007673951) | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971305607/job/164007693029) |
| `windows-tcg-boot` | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971299590/job/164007673810) | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971305607/job/164007692949) |
| `macos-compile` | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971299590/job/164007673826) | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971305607/job/164007692735) |
| `macos-phone` | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971299590/job/164007673753) | PASS — [job](https://github.com/Maftuuh1922/Gawai/actions/runs/52971305607/job/164007692882) |

## Device-lab Mac disk-safety follow-up

`mac-device.md` at `6d1e760` records host-only validation for `8f6f772`:

- `copyDisk:` stages beside the destination, checks clone/permissions/size, falls back to ordinary copy with `fsync`, then publishes with atomic `rename()`. Failure injection includes ENOSPC and verifies the old bytes survive.
- Backup stages the new backup before rotating the old primary to `data-backup.prev.img`, with rescue/rollback handling. The report explicitly notes that the two renames are individually atomic, not a crash-atomic transaction across both names.
- Restore and reset abort when the safety copy fails; all three actions reject Running and Paused states.
- Clean Intel host export passed `scripts/test.sh`, native build/signature, 18 read-only profile validations, and `--check-host` with SELinux enforcing and network off.
- **Not verified:** live Android UI invocation of Cadangkan, Pulihkan, and Reset. No local VM was started; those checks remain pending on an isolated lab disk.

## Device evidence update after delegation

`mac-device.md` at `374f9a5` adds a physical Intel Mac run at `fe7d8a92c5206e1912ccafbd806c5937f9b89b8a`, not the current PR #3 head `02ed117`:

- Stock Bash 3.2 native and universal builds passed; strict codesign verification passed.
- Two guest boots reached Home/boot completion with SELinux enforcing; installed GPS apps persisted after a manual shutdown/relaunch.
- Recents failed, clipboard paste failed, small-file transfer failed, and unattended close failed. Files CPU remained high, including about 123–201% in the recorded samples.
- USB APK transport, lock exclusion, diagnostics, disk display, and screenshot checks passed within the recorded scope.
- This is real device evidence, but it is not a current-head release pass and does not close the review findings. The v0.1 public-release decision remains **NO-GO**.

PR #3 then advanced to `369c56f` and `02ed117`. Those commits fix the observed Recents modifier delivery, ASCII paste key codes, small-file FAT/MBR layout and 32 MiB cap, Command-B/1/2 handling, and unattended close polling. The merged integration branch includes them. CI is green, but Hermes has not yet posted a device retest for `02ed117`; these are source/CI fixes, not a verified device pass. Review finding M8 is addressed in source but still needs the Mac retest. H1 and the QEMU security findings remain open.

## PR #5 evidence — integrated at `747f024`

PR [#5](https://github.com/Maftuuh1922/Gawai/pull/5), head `92ed1e8630eb0009e1436dc941a59778817d529a`, targets PR #1's branch and switches Linux x86_64 smoke from the Generic live ISO to the pinned LineageOS 24 `virtio_x86_64` disk. Its recorded Linux x86_64 TCG run reports `SMOKE PASS`: `sys.boot_completed=1`, `enforcing=1`, no zygote SIGKILL, resumed/focused QuickstepLauncher, localhost ADB, and sample APK install. CI is green (PR run `52951074578`).

The owner approved PR #5 and it is now part of `integration/preview-1` at `747f024`. The full smoke evidence remains tied to PR #5 head `92ed1e8`; the merged head has green CI but has not been re-booted locally on this Mac.

---

## Review — 2026-12-31

Independent static integration review of Gawai PRs #1–#4. No PR code or file other than this review report was modified. No VM, QEMU boot, image download, heavy build, device test, or Home verification was performed.

**Disposition:** request changes before merge/release. Confirmed findings: **20 total — 5 High, 11 Medium, 4 Low**. Hypotheses below are not included in those counts.

### Scope and remote state

| PR | Reviewed head | Reviewed base | Remote state at fetch | Latest unique CI run |
| --- | --- | --- | --- | --- |
| #1 | `0e35c9eb8b7c3d3207bc36baa4f3a162d323ee97` | `main` @ `d838c94a8da911a2f9c0cfc31c8c105ec3446895` | open, non-draft, mergeable/clean | 4/4 checks success, run `52939092928` |
| #2 | `8b1eeb813128c6ed5f1900a93b39c86c5c593fff` | #1 @ `0e35c9eb8b7c3d3207bc36baa4f3a162d323ee97` | open, non-draft, mergeable/clean | 5/5 checks success, run `52940394260` |
| #3 | `980473fa300af62df1442475d5fb3178d7a20ad6` | remote base still #1 @ `b68a3b6cb64acb008295b29deeb068ed7eb3b328` | open, non-draft, mergeable/clean | 5/5 checks success, run `52938008221` |
| #4 | `b2f5aa8257e5b44749d3e427764322bc9fa872c5` | #1 @ `0e35c9eb8b7c3d3207bc36baa4f3a162d323ee97` | open, non-draft, mergeable/clean | 6/6 checks success, run `52947195506` |

Green CI is recorded only as remote metadata. It is **not** independent device, Home, authenticated-ADB, WHPX, or Apple Silicon verification.

### Static checks performed

- `git diff --check` passed for every PR against its reported base. PR #3 also passed a direct `git diff --check` against current PR #1 `0e35c9e`.
- Python AST parsing passed for 19 changed Python files.
- Interpreter syntax checks passed for 19 changed shell scripts (`bash -n` or `sh -n` according to shebang).
- All four `ci.yml` files parsed with the available Ruby YAML parser; 19 workflow Bash blocks passed `bash -n`.
- Redacted credential/personal-path pattern scan completed without printing matched values. No credential pattern was found. The only path hits were two synthetic test fixtures in PR #2 `crates/gawai-host/src/qemu.rs:276-277`; no real personal path was observed.
- Pairwise `git merge-tree` simulations were run for #2/#3, #2/#4, and #3/#4. They did not alter the worktree.

## Confirmed findings

### High

#### H1 — Mac backup/restore/reset can delete or replace the live session disk non-atomically

- **Affected:** PR #3 `980473fa300af62df1442475d5fb3178d7a20ad6`, `native/lineage24/enforcing/devfix/preview.m:815-852`.
- **Evidence/impact:** `copyDisk:to:replace:` removes the destination before `clonefile()` succeeds (`:818-819`). `restoreData:` permits `VZVirtualMachineStatePaused` (`:830`), ignores failure of the safety copy (`:838`), then replaces `data.img` while the VZ disk attachment still exists. `resetData:` has no VM-state guard at all (`:842-852`) and also ignores safety-copy failure. A failed clone can therefore leave no active disk; a running/paused VM can continue writing the old unlinked inode while the path points at a different image. The message at `:840` that the active disk is unchanged on final-copy failure is false.
- **Recommended action:** require `VZVirtualMachineStateStopped` for backup/restore/reset; clone to a same-directory temporary file, verify size/hash and `fsync`, atomically rename only after success, and abort if the safety copy fails. Never remove the current disk before a verified replacement exists.

#### H2 — QEMU launch paths can fail open without an enforced SELinux boot line

- **Affected:** PR #1 `0e35c9e` `crates/gawai-host/src/main.rs:42`, `crates/gawai-host/src/qemu.rs:155-197`; inherited by PR #2 `8b1eeb8` `qemu.rs:155-200` and PR #4 `b2f5aa8` `qemu.rs:274-315`. ARM64-specific vacuous check: PR #4 `qemu.rs:124-137`, `native/lineage24/prepare_arm64.py:442-453`, `native/lineage24/arm64/vz_boot.m:110`.
- **Evidence/impact:** `GW_ISO_BOOT=1` selects `-cdrom` plus `-boot order=d,menu=off` and deliberately skips the direct-kernel enforcing check. The documented upstream ISO default is permissive, so this override can boot the very entry the docs say Gawai never uses. Separately, when no kernel file is found, `build_args()` still returns `Ok(args)`; the enforcing assertion only runs when `-kernel` is present. The ARM64 QEMU path boots UEFI/GRUB but only scans QEMU arguments for the word `permissive`; those arguments do not contain the guest kernel command line. `vz_boot.m --check` prints “enforcing media” after checking readability/configuration only. Actual fallback boot behavior was not executed here, but the fail-open control is confirmed.
- **Recommended action:** remove the ISO-boot override from supported launch paths; require kernel/initrd/ISO inputs explicitly; make the enforcing assertion unconditional for every boot plan; validate the selected ARM64 GRUB entry/cmdline or boot the kernel directly; do not print an enforcing verification claim without checking it.

#### H3 — The QEMU host does not implement the documented single-session data-disk lock

- **Affected:** PR #1 `0e35c9e` `crates/gawai-host/src/qemu.rs:182-186`; PR #2 `8b1eeb8` `qemu.rs:185-189`; PR #4 `b2f5aa8` `qemu.rs:301-305`; claim in PR #1 `SECURITY.md:11`.
- **Evidence/impact:** the shared host attaches `data.img` read-write with `-drive ...if=virtio` and no host advisory lock, exclusivity check, or “already open” guard. The Mac VZ path has `flock`, but the QEMU path does not. Concurrent hosts or non-cooperating writers can open the same raw disk and corrupt it; whether a particular QEMU build adds image locking was not tested and is not a portable guarantee.
- **Recommended action:** hold an exclusive host lock for the lifetime of every QEMU launch, fail closed on contention, and document that external writers must be stopped. Add a two-process regression test.

#### H4 — ARM64 “golden” disks are writable and are used directly by interactive QEMU/VZ launches

- **Affected:** PR #4 `b2f5aa8`, `native/lineage24/prepare_arm64.py:123-132`, `crates/gawai-host/src/qemu.rs:93-102`, `native/lineage24/arm64/vz_boot.m:81-84`.
- **Evidence/impact:** preparation writes derived raw disks with mode `0600`; QEMU attaches `vda.img`, `vdb.img`, and `efi_vars.fd` without `readonly=on`; the VZ helper explicitly uses `readOnly:NO`. `gawai run --guest aarch64` and the VZ helper therefore mutate the prepared source media rather than a session copy. This contradicts the pinned/golden-media model and can invalidate later verification or destroy userdata. `smoke_arm64.sh` correctly uses copies, but the normal launch paths do not.
- **Recommended action:** treat prepared media as read-only golden input; create/lock per-session copies for interactive launches, or require an explicit session directory and refuse to launch against the golden path.

#### H5 — Media-integrity guarantees are incomplete on QEMU paths

- **Affected:** PR #1 `0e35c9e` `crates/gawai-host/src/qemu.rs:74-102,200-202` and `SECURITY.md:12`; PR #2 `8b1eeb8` `qemu.rs:74-108,203-205`; PR #4 `b2f5aa8` `native/lineage24/prepare_arm64.py:500-522`, `docs/ARM64.md:15-18`.
- **Evidence/impact:** the Rust QEMU host selects media by filename/existence and never verifies the documented SHA-256 pins before `gawai run`. ARM64 `--verify` rechecks the downloaded ZIP/boot image, but `prepared()` accepts derived `vda.img`, `vdb.img`, and `efi_vars.fd` by existence only; `READY` content and derived hashes are not checked. Tampered derived media can therefore be accepted while docs say the artifacts are hash-checked.
- **Recommended action:** verify pins in the launch path immediately before boot, store and validate deterministic hashes/sizes for derived ARM64 disks and EFI vars, validate `READY`, and fail closed on any mismatch.

### Medium

#### M1 — Default x86_64 QEMU cmdline disables audit and CPU mitigations

- **Affected:** PR #1 `0e35c9e` `crates/gawai-host/src/qemu.rs:53-54`; inherited by PR #2 `8b1eeb8` `qemu.rs:53-54` and PR #4 `b2f5aa8` `qemu.rs:169-170`.
- **Impact:** every direct x86_64 launch adds `audit=0` and `mitigations=off`, reducing guest audit logging and disabling kernel CPU-vulnerability mitigations. This conflicts with `SECURITY.md`/`CONTRIBUTING.md` hardening language and the security collaboration request to remove those opt-outs.
- **Recommended action:** remove both flags from the default launch line. If a diagnostic profile is retained, make it explicit, documented, and separate from the supported/default path.

#### M2 — `--adb` enables full guest NAT and unauthenticated loopback ADB

- **Affected:** PR #1 `0e35c9e` `crates/gawai-host/src/qemu.rs:68-69,145-151`; PR #2 `8b1eeb8` `qemu.rs:68-69,265-270`; PR #4 `b2f5aa8` `qemu.rs:153-154,264-270` and `native/lineage24/prepare_arm64.py:420-428`.
- **Impact:** the host forward is correctly bound to `127.0.0.1`, but `-netdev user` also gives the guest a NAT interface with outbound networking; this is not a debugging-only restricted transport. The smoke path additionally sets insecure/unauthenticated ADB. Any local process can reach the loopback forward while smoke is running. This is **not authenticated ADB evidence**. Default interactive launch remains offline when `--adb` is absent.
- **Recommended action:** separate ADB forwarding from general NAT, restrict guest egress for smoke, and use authenticated pairing/transport. Until then, label the path explicitly as test-only insecure localhost ADB and ensure teardown cannot leave it exposed.

#### M3 — `GW_ADB_PORT` is read by smoke scripts but ignored by the host forward

- **Affected:** PR #1 `0e35c9e` `scripts/smoke.sh:13,113-114`; PR #2 `8b1eeb8` `scripts/smoke.ps1:13,115-116`; PR #4 `b2f5aa8` `scripts/smoke_arm64.sh:12,142-143`; hardcoded forward in PR #1/#2/#4 `crates/gawai-host/src/qemu.rs`.
- **Impact:** setting `GW_ADB_PORT` makes ADB target a port where this QEMU instance is not listening. A pre-existing local ADB endpoint could then be contacted, so smoke may query or modify the wrong target; users also cannot avoid a port-5555 collision.
- **Recommended action:** pass the selected port into `build_args()`/`print-args`, validate it, and verify the connected transport belongs to the spawned QEMU instance.

#### M4 — Smoke/CI success can be reported without a working QEMU or visible Home

- **Affected:** PR #1 `0e35c9e` `crates/gawai-host/src/main.rs:175-205`, `scripts/smoke.sh:100-124`; PR #2 `8b1eeb8` `scripts/smoke.ps1:99-124`; PR #4 `b2f5aa8` retains the Rust `gawai smoke` implementation and improves only the ARM64 script’s later Home gate.
- **Impact:** `gawai smoke` sleeps 400 ms, kills the child, and prints success without checking whether QEMU exited immediately or whether the accelerator initialized. The x86_64 and Windows scripts accept `Starting phase 1000`/boot-complete as “Home,” explicitly tolerate `FallbackHome`, and only print a note when focus is not a launcher. Green `linux-qemu`/`windows-build` checks therefore do not prove a guest boot, and a smoke pass does not prove visible Home.
- **Recommended action:** check child liveness/exit status and accelerator readiness; require a real resumed/focused launcher and unlocked keyguard on every platform, as PR #4’s ARM64 script attempts. Keep CI claims scoped to the gate actually executed.

#### M5 — Windows media/path handling has three confirmed regressions

- **Affected:** PR #2 `8b1eeb8` `crates/gawai-host/src/qemu.rs:167-188,207-208`; `native/lineage24/prepare.py:77-90`; `scripts/make_enforcing_ramdisk.py:139-140`.
- **Impact:**
  - `qemu_file_arg()` doubles commas for `-kernel`, `-initrd`, and `-cdrom`, where commas are literal path characters; only `-drive file=...` needs comma escaping. Paths containing commas break.
  - `extract_member()` accepts any `tar` before 7z. On Debian this selects GNU tar, which cannot extract the ISO with `-xOf`, so the documented 7z fallback is never reached.
  - The ramdisk writer sets `enforcing-ramdisk.img` read-only (`0400`) and then rewrites it directly on the next run; on Windows that maps to the read-only attribute and can make repeat smoke runs fail.
- **Recommended action:** escape commas only inside QEMU key/value drive arguments; select `tar` only where it is known to be bsdtar; replace the ramdisk output atomically and clear/recreate read-only targets on Windows.

#### M6 — Windows portable packaging can ship stale or unrelated staging files

- **Affected:** PR #2 `8b1eeb8` `scripts/package-windows.ps1:8-25`.
- **Impact:** the script never clears `dist/gawai-windows-x86_64`; it copies current files over the existing directory and then archives everything with `Compress-Archive ... "*"`. Any leftover file from a prior build or manual use is included in the release ZIP, potentially leaking local files or shipping obsolete binaries/scripts.
- **Recommended action:** recreate a fresh staging directory for every package and archive only an explicit allowlist. Verify the ZIP entries against that list before upload.

#### M7 — Smoke/tool downloads lack a stable integrity pin

- **Affected:** PR #1 `0e35c9e` `scripts/make_smoke_apk.sh:34-38`; PR #2 `8b1eeb8` `scripts/make_smoke_apk.ps1:40-41` and `scripts/install-qemu-windows.ps1:34-38`.
- **Impact:** the Android platform-28 ZIP is downloaded without a size/hash check; PowerShell extracts the entire archive. The QEMU installer does compare SHA-512, but the expected value is downloaded from the same origin at run time rather than pinned, so it detects corruption but not a compromised distribution endpoint.
- **Recommended action:** pin SHA-256 and size for the Android archive, extract only the required member, and pin the official QEMU installer hash in source (optionally also verifying the published checksum file).

#### M8 — Mac “send one file” creates a FAT16 volume without its total-sector count

- **Affected:** PR #3 `980473fa300af62df1442475d5fb3178d7a20ad6`, `native/lineage24/enforcing/devfix/preview.m:191-204`.
- **Impact:** the BPB sets bytes/sector, sectors/cluster, reserved sectors, FAT count/size, and root entries, but never writes `BPB_TotSec16` at offset 19 or `BPB_TotSec32` at offset 32. The calculated volume is below 65,535 sectors, so the 16-bit field is required. The resulting image can be rejected or mis-sized by FAT tooling/Android.
- **Recommended action:** write and validate the total-sector field, then add a host-only `fsck`/structural test for `writeTransferImage()` before exposing the menu action.

#### M9 — Mac install can recursively delete an arbitrary `GW_PREVIEW_DEST`

- **Affected:** PR #1 `0e35c9e` `native/lineage24/enforcing/devfix/preview.sh`; current PR #3 `980473f` `preview.sh:135-137`.
- **Impact:** with `GW_PREVIEW_REPLACE=1`, the script runs `rm -rf "$app"` on any existing path. A typo, empty/incorrect environment layout, or non-`.app` destination can delete a directory tree rather than replace an app bundle.
- **Recommended action:** require a non-root `.app` bundle path, refuse `/`/home/source directories, stage in the destination parent, and use an atomic exchange/rename with a rollback copy.

#### M10 — ARM64 VZ helper may overwrite the prepared EFI variable store

- **Affected:** PR #4 `b2f5aa8` `native/lineage24/arm64/vz_boot.m:52-59`.
- **Impact:** if `initWithURL:` returns nil, the helper creates a store at the same path with `VZEFIVariableStoreInitializationOptionAllowOverwrite`. A malformed, incompatible, or temporarily unreadable prepared `efi_vars.fd` can therefore be destroyed instead of failing closed.
- **Recommended action:** never overwrite prepared media from the helper. Create a separate session VZ variable store, preserve the source, and report incompatible/corrupt stores as errors.

#### M11 — ARM64 smoke preparation reads the whole super partition into memory

- **Affected:** PR #4 `b2f5aa8` `native/lineage24/prepare_arm64.py:392-417`.
- **Impact:** the documented image has an approximately 4 GiB `super` partition. The code reads it all into `super_blob`, writes a full temporary copy, slices/copies vendor, and reads the patched vendor again. This can exhaust memory on the modest hosts the smoke path is meant to support, before QEMU starts.
- **Recommended action:** patch only the vendor extent through a bounded offset-aware tool or stream, avoid whole-super buffering, and add a memory/disk-space preflight.

### Low

#### L1 — Mac Phone ignores the documented `GW_MEDIA_ROOT` override

- **Affected:** PR #1 `0e35c9e` `README.md:73` and `native/lineage24/enforcing/devfix/preview.sh`; PR #3 `980473f` `native/lineage24/enforcing/devfix/preview.m:1006-1008`.
- **Impact:** `preview.sh` prepares/checks the override location, but the app’s `asset()` always uses `NSHomeDirectory()/Library/Application Support/...`. A build prepared with a custom `GW_MEDIA_ROOT` can pass host checks and then launch with different or missing media.
- **Recommended action:** pass the resolved media root into the app at build time or read the same environment override in `asset()`; test with an isolated HOME/root.

#### L2 — Universal Mac documentation overstates the build fallback

- **Affected:** PR #3 `980473f` `native/lineage24/enforcing/devfix/preview.sh:93-107`; `docs/MAC_HOST.md:14`.
- **Impact:** the script warns and produces a native-only binary when either Rust target is unavailable, while the docs state the app is compiled for both architectures. A release built under that fallback could be mislabeled universal.
- **Recommended action:** fail for release/universal builds, or record/print the actual architectures and make the docs conditional.

#### L3 — GPS Test build leaves its temporary signing keystore behind

- **Affected:** PR #1 `0e35c9e` `native/lineage24/gps/build.sh:21-32`.
- **Impact:** unlike the Monitor and Drive scripts, this script has no cleanup trap for `$w/local.p12` or the scratch directory. The key is test-only and randomly password-protected, but it unnecessarily remains on disk.
- **Recommended action:** add a cleanup trap for the scratch directory/keystore and avoid retaining signing material after the APK is produced.

#### L4 — Documentation contains contradictory or stale claims

- **Affected:** PR #1 `0e35c9e` `docs/SUPPORT.md:12-13`, `docs/SMOKE.md:44-49`, `SECURITY.md:5-12`; PR #3 `980473f` `docs/VERIFY.md:21-22`; PR #4 `b2f5aa8` `docs/ARM64.md:28-31`, `docs/SUPPORT.md:12-13`.
- **Impact:** support tables say ADB is “Not available” while smoke opens it; smoke docs imply Home while x86_64/Windows accept boot-complete/FallbackHome; security docs state no NIC, a single-session lock, and hash checks without scoping those claims to the Mac path; ARM64 docs say Gawai refuses permissive boot although the QEMU check does not inspect the guest cmdline; `docs/VERIFY.md` numbers two items as 10.
- **Recommended action:** scope each claim to the exact backend/path, distinguish default interactive behavior from insecure smoke ADB/NAT, correct the numbering, and update PR #3’s stale base reference before merge.

## Hypotheses requiring runtime validation

These are not counted as confirmed findings.

- **Tentative Medium — Windows argument quoting:** `smoke.ps1` and the Windows CI job manually build one `Start-Process -ArgumentList` string. Exotic paths containing quotes, trailing backslashes, `&`, or `%` may be reparsed incorrectly. No Windows runtime or PowerShell parser was available; validate with a Windows path matrix.
- **Tentative Medium — Mac wake event:** `wakeScreen:` sends Shift keyDown/keyUp with a Shift modifier but no preceding Shift `flagsChanged:` event. It may not wake every guest configuration even though it no longer sends Space. Requires an Intel Mac guest check.
- **Tentative Low/Medium — ARM64 VZ run lifetime:** `vz_boot.m` waits on a semaphore that is never signaled after start, so run mode appears intentionally non-returning and has no graceful stop path. Confirm intended CLI behavior on an M-series Mac.
- **Tentative Medium — ARM64 Home gate portability:** the new launcher gate requires `mDreamingLockscreen=false`; Android variants that omit that field may fail despite a correct launcher. Current CI is green, but only for the pinned image.

## What could not be verified

- No physical Mac, Windows/WHPX, Apple Silicon/M-series, native AArch64, or authenticated-ADB result was produced by this review.
- `docs/collab/mac-device.md` records host build checks for PR #1 `b68a3b6` and a failed PR #3 `7ac5de5` native-only build; it does not verify current PR #3 head `980473f` or Android Home.
- Remote CI for all four heads is green, but job metadata was not treated as device/Home evidence. In particular, `gawai smoke` and `windows-tcg-boot` execute weaker gates than full Home verification.
- No Rust/C/Objective-C compilation, PowerShell parsing, Python unit test, FAT mount/fsck, archive extraction, LZ4 round-trip, notarization, or release-signing check was run.
- No upstream image was downloaded, so GRUB defaults, actual fallback boot behavior, and derived-image hashes could not be independently inspected.
- Pairwise merges were simulated; a combined four-PR integration tree was not built or tested.
- Pattern scanning reduces risk but cannot prove the absence of all secrets or personal data.

## Merge-order and conflict assessment

Recommended order: **#1 → #2 → #3 → #4**.

1. Merge #1 first; it is the `main` base for the other work.
2. Update/rebase PR #3 onto current #1 `0e35c9e` before merge. Its remote `baseRefOid` remains `b68a3b6`, although its direct diff against `0e35c9e` is whitespace-clean.
3. Merge #2 before #4 so the ARM64 QEMU path can inherit/reuse the Windows path and display fixes. This requires semantic reconciliation in `qemu.rs`, not just textual conflict resolution: PR #4’s pflash/vda/vdb paths currently do not use PR #2’s escaping helper.
4. Merge #3 before the final #4/docs consolidation so `scripts/test.sh` retains both `test_mac_host` and `test_prepare_arm64`.

Pairwise `git merge-tree` results:

| Pair | Conflicting paths |
| --- | --- |
| #2 + #3 | `.gitignore` |
| #2 + #4 | `.gitignore`, `README.md`, `crates/gawai-host/src/qemu.rs`, `docs/SUPPORT.md` |
| #3 + #4 | `.gitignore`, `docs/SUPPORT.md`, `scripts/test.sh` |

`.github/workflows/ci.yml` auto-merged in all three simulations, but the combined job list still needs review. The `.gitignore` conflicts are adjacent allowlist additions and should be resolved by taking the union, not by dropping entries.

## Documentation-consistency and release-claim summary

- **Consistent:** the tree is described as experimental; guest images are not committed; the Mac Phone path is offline with a direct enforcing cmdline; no-ADB QEMU defaults have no NIC; ad-hoc signing is not notarization; Windows QEMU/images are not bundled; ARM64 M-series boot is explicitly unverified.
- **Drift/overclaim:** the security/support/smoke claims listed in H2, H3, H5, M2, M4, and L4 need backend-specific wording. PR #3’s backup/restore/reset safety claim (`docs/MAC_HOST.md:32-33`) is not supported by the implementation. PR #4’s “refuses permissive” and “golden media” language is stronger than the code.
- **Release gates:** do not claim a public Windows ZIP, universal Mac app, verified ARM64 media, authenticated ADB, or device/Home readiness from the current green CI. Windows ZIP staging, Mac signing/notarization, media pins, and real-platform checks remain release gates.
- **SELinux/network posture:** the Mac direct-kernel cmdline remains enforcing with empty NIC/share arrays, and ARM64 preparation sets persist `android_selinux_permissive=0`; however, the QEMU fail-open path and vacuous ARM64 check mean the blanket “always enforcing” claim is not yet proven. Loopback smoke ADB is unauthenticated and also enables guest NAT; it must not be described as authenticated ADB.

---

## CI — 2026-12-31

Snapshot: 2026-12-31T10:32:31Z. Scope: PRs #1–#4 and the in-progress local integration merge. Evidence came from fresh Git refs, `gh` Actions APIs/logs, and static workflow inspection only; no local VM or build was run.

### Current status

| Item | Head | Current checks | Exact remote evidence |
| --- | --- | --- | --- |
| PR #1 | `0e35c9eb8b7c3d3207bc36baa4f3a162d323ee97` | Green: `portable`, `linux-qemu`, `windows-build`, `macos-compile` (4 unique checks; push + PR = 8 check runs) | [checks](https://github.com/Maftuuh1922/Gawai/pull/1/checks), [PR run 52939092928](https://github.com/Maftuuh1922/Gawai/actions/runs/52939092928), [push run 52939086383](https://github.com/Maftuuh1922/Gawai/actions/runs/52939086383) |
| PR #2 | `8b1eeb813128c6ed5f1900a93b39c86c5c593fff` | Green: PR #1 checks plus `windows-tcg-boot` (5 unique; 10 check runs) | [checks](https://github.com/Maftuuh1922/Gawai/pull/2/checks), [PR run 52940394260](https://github.com/Maftuuh1922/Gawai/actions/runs/52940394260), [push run 52940389019](https://github.com/Maftuuh1922/Gawai/actions/runs/52940389019) |
| PR #3 | `980473fa300af62df1442475d5fb3178d7a20ad6` | Green: PR #1 checks plus `macos-phone` (5 unique; 10 check runs) | [checks](https://github.com/Maftuuh1922/Gawai/pull/3/checks), [PR run 52938008221](https://github.com/Maftuuh1922/Gawai/actions/runs/52938008221), [push run 52938001501](https://github.com/Maftuuh1922/Gawai/actions/runs/52938001501) |
| PR #4 | `b2f5aa8257e5b44749d3e427764322bc9fa872c5` | Green: PR #1 checks plus `linux-arm64` and `linux-arm64-tcg` (6 unique; 12 check runs) | [checks](https://github.com/Maftuuh1922/Gawai/pull/4/checks), [PR run 52947195506](https://github.com/Maftuuh1922/Gawai/actions/runs/52947195506), [push run 52947188603](https://github.com/Maftuuh1922/Gawai/actions/runs/52947188603) |
| Integration `integration/preview-1` | Not published | **Not started:** remote branch, PR, and Actions runs were all absent at this snapshot; no integration check URL exists yet | Branch API: 404; head PR query: empty; branch run query: empty |

The read-only merge-worktree `.github/workflows/ci.yml` is present and contains the expected eight-job union: `portable`, `linux-qemu`, `linux-arm64`, `linux-arm64-tcg`, `windows-build`, `windows-tcg-boot`, `macos-compile`, and `macos-phone`. It preserves the PR #2 Windows installer/tests, PR #3 universal macOS and bash 3.2 checks, and PR #4 ARM64/VZ compile checks.

### Historical failed/cancelled jobs

| Root cause | Evidence | Fix / current state |
| --- | --- | --- |
| Retired `macos-14` label cancelled jobs before runner assignment (`runner_id=0`, no runner name) | [PR #1 run 52929613217, job 163868949876](https://github.com/Maftuuh1922/Gawai/actions/runs/52929613217/job/163868949876), [PR #2 run 52934645554, job 163885653471](https://github.com/Maftuuh1922/Gawai/actions/runs/52934645554/job/163885653471), [PR #4 run 52936222525, job 163890941313](https://github.com/Maftuuh1922/Gawai/actions/runs/52936222525/job/163890941313) | All four current heads and the merge workflow use `macos-latest`; current macOS jobs have assigned runners and pass. |
| PowerShell one-item array unwrapped to a string, so `$py[0]` became `C` (`The term 'C' is not recognized`) | [PR #2 run 52934645554, job 163885653916](https://github.com/Maftuuh1922/Gawai/actions/runs/52934645554/job/163885653916) | Fixed by returning `{Exe, Prefix}` and preferring `python.exe`; current PR #2 Windows tests pass. |
| Chocolatey QEMU download stalled for roughly 12 minutes on the 190 MB installer, consuming the install window | [PR #2 run 52935208792, job 163887551115](https://github.com/Maftuuh1922/Gawai/actions/runs/52935208792/job/163887551115) | The job eventually passed, while the run was cancelled by `macos-14`. Current workflow uses winget then the official SHA-512-checked installer, with 15-minute step timeouts; preserved in the merge workflow. |
| macOS Phone compile/link failures: unavailable VZ audio `new` APIs, signedness errors, then missing x86_64 `_gw_write_usb` symbols in the universal link | [run 52934864204, job 163886388547](https://github.com/Maftuuh1922/Gawai/actions/runs/52934864204/job/163886388547), [run 52935223559, job 163887601421](https://github.com/Maftuuh1922/Gawai/actions/runs/52935223559/job/163887601421) | Current PR #3 builds both Rust archives and `lipo`s them; `macos-phone` passes. |
| bash 3.2 nounset check could not run because building bash 3.2 under GCC 14 failed (`shell_version_string` / `show_shell_version` implicit declarations) | [run 52937219023, job 163894247643](https://github.com/Maftuuh1922/Gawai/actions/runs/52937219023/job/163894247643), [run 52937684383, job 163895803577](https://github.com/Maftuuh1922/Gawai/actions/runs/52937684383/job/163895803577) | Current PR #3 runs the check with macOS `/bin/bash` 3.2.57; the log confirms the empty-array rejection and nounset test pass. Preserved in the merge workflow. |
| ARM64 VZ helper used unavailable `new` initializers and removed `VZEFIVariableStoreOptionAllowNvramWrites` | [run 52940396517, job 163904885508](https://github.com/Maftuuh1922/Gawai/actions/runs/52940396517/job/163904885508), [run 52940583318, job 163905508855](https://github.com/Maftuuh1922/Gawai/actions/runs/52940583318/job/163905508855) | Fixed with supported `init` / `initWithURL:` APIs; current PR #4 `macos-compile` passes and the merge workflow retains the helper compile. |

### Workflow audit

- **Duplicates:** no duplicate YAML keys or job IDs were found at any of the four heads or in the merge-worktree `ci.yml`.
- **Matrices:** no `strategy.matrix` is used. Coverage is by explicit jobs; the merge workflow has all eight expected jobs, but the platform gaps below remain.
- **Runner labels:** `ubuntu-latest`, `windows-latest`, `macos-latest`, and `ubuntu-24.04-arm` all received runners in current successful jobs. `macos-14` is retired. Current `macos-latest` is an ARM64 macOS image, so there is no Intel macOS runner.
- **Concurrency/cancellation:** no `concurrency` block exists. Every head produced separate push and pull_request runs with duplicate check names. Historical cancelled run conclusions were caused by the `macos-14` job cancellation, not by concurrency; other jobs in those runs could still succeed.
- **Timeouts:** only `windows-tcg-boot` has a job timeout (90 minutes), and its QEMU install steps have 15-minute timeouts. All other jobs inherit the six-hour default.
- **Artifacts:** only PR #2 produces artifacts: the Windows ZIP and `windows-tcg-boot-logs`. Current artifacts expire 2027-03-31 under the repository default; workflows set no `retention-days` and no `if-no-files-found: error`. Linux, macOS, and ARM64 jobs retain no test/boot artifacts.

### Recommendations only

1. Keep the eight-job integration union and add a YAML duplicate-key/job lint check so future merges cannot silently drop or redefine a job.
2. Add workflow concurrency keyed by branch/PR with `cancel-in-progress: true`, or otherwise avoid duplicate push + PR checks; add top-level `permissions: contents: read`.
3. Set explicit job timeouts and artifact retention; use `if-no-files-found: error` for required packages and upload serial/test logs from every boot job.
4. Strengthen boot gates: Linux x86_64 and ARM64 currently call `gawai smoke`, which only starts QEMU paused for 400 ms. Invoke the full smoke scripts or equivalent gates for `sys.boot_completed`, enforcing SELinux, ADB, the real launcher, and sample APK install.
5. Strengthen Windows `windows-tcg-boot`: it stops after the first `Linux version|init:|Android|generic_init|SELinux` serial match, so it proves kernel/early-guest start only—not Home, ADB, or APK install.
6. Add hardware-backed jobs or documented manual gates for Intel macOS VZ, Apple Silicon VZ, Windows WHPX, and Linux KVM; current hosted jobs do not prove those paths.

### Remaining CI coverage limits

- Windows TCG proves only early kernel/guest serial output; `windows-build` proves QEMU process start, not a guest boot.
- Linux x86_64 and ARM64 Actions jobs prove build/detect/QEMU start only; the full Home/ADB/APK smoke scripts are not invoked by CI.
- macOS jobs compile and run host/UI tests; they do not boot Virtualization.framework. `macos-latest` is ARM64, and Intel Mac evidence remains a separate device-lab build check.
- No hosted job proves KVM, WHPX, or M-series VZ boot. No CI job proves authenticated ADB; smoke ADB is localhost-only and insecure by design.
- No CI coverage for real USB, graphics/audio behavior, performance, GUI interaction, or long-running watchdog stability.

---

## Release-check — 2026-12-31

### Scope and release status

- Release-check branch: `integration/release-check-preview-1`, based on `collab/notes` at `2e0e88599906064f746ac671ed65eec0ccb756f7`.
- Reviewed every `docs/collab/*.md`, the actual files at PR #1–#5 heads, and fresh GitHub PR/check/artifact metadata. No VM, boot, image download, or heavy build was run for this check.
- This is a **source/developer preview**, not a signed public release. The only binary artifact observed is an unsigned Windows CI ZIP. Mac Developer ID signing/notarization is pending; Windows has no MSI or Authenticode signature; Linux native install/package lifecycle is unverified; Apple Silicon VZ ARM guest unverified.
- The five PRs are open and mergeable, with no review decision returned by GitHub. Green CI is build evidence, not release approval.

Evidence labels used below:

- **TERVERIFIKASI**: a recorded real-device or booted-guest result tied to a full Git SHA. The cell states exactly what did and did not run.
- **BUILD SAJA/CI**: compile, unit/UI-host tests, artifact creation, or a short QEMU start without the claimed guest outcome.
- **BELUM DIUJI PERANGKAT ASLI**: no result from the named physical target, or no native-host result where the existing evidence came from another architecture.

### Fresh PR and CI snapshot

| PR | Head SHA | Base | Fresh CI result | Actual CI scope |
| --- | --- | --- | --- | --- |
| [#1](https://github.com/Maftuuh1922/Gawai/pull/1) | `0e35c9eb8b7c3d3207bc36baa4f3a162d323ee97` | `main` | [Run 52939092928](https://github.com/Maftuuh1922/Gawai/actions/runs/52939092928): all 4 unique jobs green | Portable tests; Linux QEMU start; Windows build/detect; macOS compile. `gawai smoke` only starts and stops a paused QEMU process. |
| [#2](https://github.com/Maftuuh1922/Gawai/pull/2) | `8b1eeb813128c6ed5f1900a93b39c86c5c593fff` | PR #1 branch | [Run 52940394260](https://github.com/Maftuuh1922/Gawai/actions/runs/52940394260): all 5 unique jobs green | Adds Windows tests/build/portable ZIP and a real Windows-runner TCG guest-serial start. The boot job stops after kernel serial, before Home/ADB/APK. |
| [#3](https://github.com/Maftuuh1922/Gawai/pull/3) | `02ed11776a83122edd62b16c54fa81a6634fbb90` | PR #1 branch | [Run 52951169210](https://github.com/Maftuuh1922/Gawai/actions/runs/52951169210): all 5 unique jobs green | Universal Mac compile, host UI tests, bash 3.2 nounset check; no Virtualization.framework guest boot. Source fixes for Recents, paste, USB file layout, shortcuts, and close still need a device retest. |
| [#4](https://github.com/Maftuuh1922/Gawai/pull/4) | `b2f5aa8257e5b44749d3e427764322bc9fa872c5` | PR #1 branch | [Run 52947195506](https://github.com/Maftuuh1922/Gawai/actions/runs/52947195506): all 6 unique jobs green | Adds native ARM64 runner and x86_64 TCG jobs, but both use short `gawai smoke`; macOS job compiles the VZ helper only. |
| [#5](https://github.com/Maftuuh1922/Gawai/pull/5) | `92ed1e8630eb0009e1436dc941a59778817d529a` | PR #1 branch | [Run 52951074578](https://github.com/Maftuuh1922/Gawai/actions/runs/52951074578): all 4 unique jobs green | CI retains short QEMU gates; the separate recorded Linux x86_64 TCG smoke run reports full Home/ADB/APK success. Included in integration head `747f024`. |

The Windows CI artifact `gawai-windows-x86_64` has GitHub artifact digest `sha256:559d8102984dab33b9aa46649816bae7df0650d405bd1654a47215ffde7fc1d5` and size 259140 bytes. This is an artifact-archive digest, **not** an Authenticode signature or a published checksum for the inner ZIP.

### Platform readiness matrix

| Platform | TERVERIFIKASI | BUILD SAJA/CI | BELUM DIUJI PERANGKAT ASLI |
| --- | --- | --- | --- |
| Mac Intel | Physical Intel Mac/macOS 26.7.5 at `fe7d8a9`: native/universal builds and strict codesign passed; two boots reached Home with enforcing SELinux; lock, APK USB transport, diagnostics, screenshot, wake/typing passed. Recents, paste, small-file transfer, and unattended close failed; Files CPU stayed high. Current `02ed117` contains source fixes but has no device retest. | PR #3 `02ed11776a83122edd62b16c54fa81a6634fbb90`: `macos-compile` and `macos-phone` green, universal binary and host UI tests. | Rebuild/boot `02ed117` on Intel; verify Recents, paste, small/large file, close, shortcuts, Files CPU, Home, GPS, audio, USB, clean-account install; Developer ID/notarization. |
| Apple Silicon Mac | None for an ARM64 VZ guest. | PR #3 `02ed117` universal Mac build; PR #4 `b2f5aa8` `macos-compile` compiles `native/lineage24/arm64/vz_boot.m`. | M-series VZ ARM boot, Home, graphics, shutdown, and install smoke. The x86_64 Phone guest is correctly unsupported on Apple Silicon. |
| Linux x86_64 | PR #5 `92ed1e8630eb0009e1436dc941a59778817d529a` on Linux x86_64 TCG: `SMOKE PASS`, `sys.boot_completed=1`, `enforcing=1`, QuickstepLauncher resumed/focused, localhost ADB, and `dev.gawai.smoke` installed. PR #5 is included in integration head `747f024`; the full smoke was not rerun at the merge commit. | Integrated `linux-qemu` CI is green but only proves build/detect/short QEMU start. | Same-SHA integrated full smoke and shutdown; KVM path; native `install-linux.sh` smoke; `.deb`/`.tar.gz` install, upgrade, and removal lifecycle. |
| Linux ARM64 | Guest evidence only: `scripts/smoke_arm64.sh` SMOKE PASS at `0972b6a465191deb1b730f9cc880a70a4e1b8d5e` on **Linux x86_64 TCG**, with enforcing SELinux, QuickstepLauncher Home, localhost ADB, and `dev.gawai.smoke` installed. Current `b2f5aa8` notes also record the stricter Home gate and a watchdog-clean reboot through guest 443s. | PR #4 `b2f5aa8`: all 12 check runs green, including `linux-arm64` on `ubuntu-24.04-arm` and `linux-arm64-tcg`; those jobs run short QEMU smoke, not full Home/ADB/APK. | Native Linux aarch64 Home/ADB/APK, KVM, install/package lifecycle. Do not relabel x86_64 TCG evidence as native aarch64. |
| Windows x86_64 | Guest serial only at current head `8b1eeb813128c6ed5f1900a93b39c86c5c593fff` on `windows-latest` TCG: SeaBIOS and Linux kernel start. CI log artifact digest: `sha256:99b96b1c7d673e7ced3230d6659bf542773e60a39a92d522cf0faedc1f44d93e`. | PR #2 all 5 unique jobs green; portable ZIP built. QEMU 11.2.0 TCG detect/start passed. | Real Windows PC; WHPX; Home/ADB/APK; full `scripts/smoke.ps1`; ZIP install smoke. ZIP is unsigned, no MSI exists. |

### Release blockers

1. **Security policy is not closed.** PR #1/#2/#4 `crates/gawai-host/src/qemu.rs` still emits `audit=0` and `mitigations=off`; `--adb` adds `androidboot.insecure_adb=true`. PR #4 also enables insecure ADB on the writable ARM64 smoke copy. Loopback-only forwarding limits exposure but does **not** authenticate adbd and is not release evidence for an authenticated ADB policy. `GW_ISO_BOOT=1` also exposes the upstream ISO GRUB path whose default is permissive; the enforcing guard is bypassed on that branch. Remove/reject these overrides and obtain security-owner sign-off before any public preview.
2. **The x86_64 guest is only partially release-ready.** PR #5 records a full Linux x86_64 TCG Home/ADB/APK pass and is now integrated, but the merge commit lacks a same-SHA full smoke/shutdown/package result. Windows CI reaches only kernel serial; the current Mac head has no fresh Android boot. A full same-SHA Home → ADB → sample-APK → shutdown pass is still missing on the integrated candidate and on Windows/macOS.
3. **The physical device matrix is incomplete.** Current Intel Mac, real Windows/WHPX, native Linux aarch64/KVM, and M-series VZ ARM runs are all outstanding. ARM64 Home/ADB/APK evidence remains Linux x86_64 TCG only.
4. **Distribution gates are open.** Mac Developer ID/notarization pending; Windows ZIP unsigned and no MSI; Linux native install/package lifecycle unverified; no signed/public v0.1 artifact or release tag exists.
5. **Release and QA documentation handoffs are not integrated.** No `gawai/release` or `gawai/qa-docs` branch was visible in the fresh remote snapshot. `release.md` and `qa-docs.md` contain work-in-progress checkpoints, not completed packaging or user-doc deliverables.
6. **The support docs need reconciliation.** PR #2/#3 `docs/SUPPORT.md` say no pinned ARM64 image exists; PR #4 fixes that. The support matrix says ADB is unavailable while smoke explicitly opens localhost insecure ADB. QA docs must state the difference between default offline use and disposable smoke, and must not call smoke ADB authenticated.
7. **Licenses and provenance need final intake.** Gawai source is Apache-2.0 and `NOTICE` identifies downloaded third-party media. QEMU is GPL-2.0 and intentionally not bundled. Release must preserve `LICENSE`/`NOTICE`, record upstream media licenses and hashes, and decide whether any dependency inventory is required. Do not redistribute Android images without the appropriate rights.

### Existing packaging intake — reuse, do not replace

| Platform | Existing producer/layout to intake | Release-check status |
| --- | --- | --- |
| Mac | `native/lineage24/enforcing/devfix/preview.sh` produces `~/Applications/Gawai Phone.app` or `GW_PREVIEW_DEST`; bundle ID `local.gawai.enforcing.phone`, executable `GawaiPreview`, resources `Gawai-GPS-Test.apk`, `Gawai-GPS-Monitor.apk`, `Gawai-GPS-Drive.apk`, entitlement `com.apple.security.virtualization`. `scripts/notarize-macos.sh` is the existing signing/notarization path. | Intake this bundle. Ad-hoc signing is local-only; Developer ID/notarization handoff pending. |
| Windows | `scripts/package-windows.ps1` produces `dist/gawai-windows-x86_64.zip` and CI artifact `gawai-windows-x86_64`. | Intake this ZIP; unsigned, no MSI, no QEMU/media. Require final inner-ZIP SHA-256 and signature decision. |
| Linux | `scripts/install-linux.sh` installs `gawai` and `gawai-apk` under `${PREFIX:-$HOME/.local}/bin`. Release owner reports existing WIP `packaging/release/release.py` for `.deb`/`.tar.gz` intake. | Reuse the release owner's layout. The reported dry run used a tiny non-Gawai fixture; no real package lifecycle is verified. |
| ARM64 | Same Linux host binaries; `prepare_arm64.py` downloads pinned media; `vz_boot.sh` builds the headless Mac helper. | No second packaging system. Media remains external and hash-checked. |

Windows ZIP contents from the existing packager:

```text
gawai.exe
gawai-apk.exe
LICENSE
NOTICE
README.md
docs/WINDOWS.md
docs/SMOKE.md
docs/MEDIA.md
docs/SUPPORT.md
scripts/smoke.ps1
scripts/install-windows.ps1
scripts/windows-env.ps1
scripts/make_smoke_apk.ps1
scripts/make_enforcing_ramdisk.py
scripts/lz4_block.py
native/lineage24/prepare.py
```

### Beginner safety and source-preview rules

- These commands reproduce the inspected PR heads; they are **not** a merged v0.1 release. Use one head at a time and do not mix files between PRs. After integration, use the reviewed release commit/tag instead.
- Use a disposable user account or test data. Back up the media directory before first boot. Allow at least 12 GiB for x86_64 media and roughly 25–30 GiB for ARM64 raw disks plus download/conversion scratch.
- Keep SELinux enforcing. Never boot the x86_64 ISO GRUB default/permissive entry, never bypass a hash mismatch, and do not add a public ADB listener or shared folder.
- Default interactive launches are offline. Smoke tests alone add localhost ADB and currently use insecure adbd on a disposable session; that is not an authenticated-ADB release pass.
- Record `git rev-parse HEAD`, host model/OS, selected accelerator, media hashes, serial log, and pass/fail for every claim. A host title, compile, or `boot_completed` line alone is not proof of visible Home.
- TCG is software emulation and can take many minutes. Do not “fix” a timeout by weakening SELinux or security flags.

| Guide | Head to check out |
| --- | --- |
| Mac Intel / PR #3 Mac host | `980473fa300af62df1442475d5fb3178d7a20ad6` |
| Apple Silicon ARM64 helper / PR #4 | `b2f5aa8257e5b44749d3e427764322bc9fa872c5` |
| Linux x86_64 / PR #1 | `0e35c9eb8b7c3d3207bc36baa4f3a162d323ee97` |
| Linux ARM64 / PR #4 | `b2f5aa8257e5b44749d3e427764322bc9fa872c5` |
| Windows x86_64 / PR #2 | `8b1eeb813128c6ed5f1900a93b39c86c5c593fff` |

### Mac Intel — source/developer preview

**Prerequisites:** Intel Mac; macOS 15+ for USB APK transfer; Xcode command-line tools/clang; Python 3; Rust with Apple targets; JDK and Android build tools for the GPS helper APKs; about 12 GiB free. A Developer ID is only for distribution and is not required for a local ad-hoc build.

**Install/build and first run:**

```sh
git clone https://github.com/Maftuuh1922/Gawai.git
cd Gawai
git checkout 980473fa300af62df1442475d5fb3178d7a20ad6
export PATH="$HOME/.cargo/bin:$PATH"
python3 -B native/lineage24/prepare.py --download
GW_PREVIEW_NATIVE_ONLY=1 GW_PREVIEW_DEST="$PWD/Phone.app" \
  /bin/bash native/lineage24/enforcing/devfix/preview.sh
./scripts/doctor.sh
"$PWD/Phone.app/Contents/MacOS/GawaiPreview" --check-host
"$PWD/Phone.app/Contents/MacOS/GawaiPreview"
```

`preview.sh` refuses to overwrite an existing `Phone.app` unless `GW_PREVIEW_REPLACE=1` is set. Do not set that flag until the old app and session disk are backed up. On a fresh machine, `doctor.sh` can report missing media before `preview.sh` creates the Phone derivative; run it again after the build.

**Expected verification:**

- `--check-host` prints `host=x86_64 vz_intel_guest=yes` and exits 0.
- The app reaches visible Home with SELinux enforcing, no NIC, and no shared folders.
- Open Launcher, Gallery, Settings, and Files; test click, swipe, typing, Back/Home, pointer corners, scrolling, pause/resume, and close/restart.
- Confirm installed APKs persist after a normal restart and that closing requests guest stop. Keep `data.img` at exactly 2147483648 bytes.
- Follow `docs/VERIFY.md` for CPU, latency, GPS consent, USB, audio, and clean-account checks. Scan the same-session serial log with:

```sh
python3 -B scripts/measure_mac.py serial \
  "$HOME/Library/Application Support/Gawai/native/lineage24/preview5/phone-v1/serial.log"
```

**Current blocker:** `980473f` has green macOS CI but no fresh physical Intel rebuild/boot in the checked notes. The recorded Intel build at `b68a3b6` is not a current-head guest pass.

**Rollback/safety:** quit the guest, move `Phone.app` aside rather than deleting it, and preserve the entire `~/Library/Application Support/Gawai/native/lineage24/` directory. Restore the previous app/media pair together. Ad-hoc signing is not notarization; Developer ID signing and notarization remain release-owner work.

### Apple Silicon Mac — ARM64 helper, experimental

**Prerequisites:** Apple Silicon Mac; macOS 13+ with Xcode command-line tools/clang and Virtualization.framework; Python 3; curl; `qemu-img`; roughly 25–30 GiB free. The PR #3 universal Phone app cannot boot the x86_64 guest on Apple Silicon; use the separate PR #4 ARM64 media/helper path.

**Prepare and validate:**

```sh
git clone https://github.com/Maftuuh1922/Gawai.git
cd Gawai
git checkout b2f5aa8257e5b44749d3e427764322bc9fa872c5
python3 -B native/lineage24/prepare_arm64.py --download
./native/lineage24/arm64/vz_boot.sh --check
```

**Optional boot attempt, only on disposable media:**

```sh
./native/lineage24/arm64/vz_boot.sh
```

**Expected verification:** `--check` should validate ARM64 EFI media, zero NICs, zero shares, and enforcing media. A real release pass still requires an M-series boot to visible QuickstepLauncher Home, a clean shutdown, and same-SHA logs. The helper is headless and writes serial output to stdout; it does not provide the Mac Phone UI or VZ ADB forwarding.

**Current blocker:** no M-series hardware result exists. `macos-compile` only proves that `vz_boot.m` compiles.

**Rollback/safety:** the helper attaches the prepared system and userdata disks writable. Keep a copy of `~/Library/Application Support/Gawai/native/lineage24/arm64/` before booting. The ad-hoc helper is under `run-vz-arm64/`; preserve or move it for rollback. Do not treat a successful `--check` as a boot pass.

### Linux x86_64 — source/developer preview

**Prerequisites:** Debian/Ubuntu x86_64; Python 3; Rust; QEMU; adb; bsdtar/libarchive; liblz4; `aapt`, `apksigner`, `zipalign`; JDK `keytool`; about 12 GiB free. KVM is optional; without usable `/dev/kvm`, Gawai warns and uses TCG.

**Install/build and smoke:**

```sh
sudo apt-get update
sudo apt-get install -y qemu-system-x86 qemu-utils adb python3 curl \
  libarchive-tools liblz4-1 aapt apksigner zipalign default-jdk-headless \
  openssl build-essential dosfstools
git clone https://github.com/Maftuuh1922/Gawai.git
cd Gawai
git checkout 0e35c9eb8b7c3d3207bc36baa4f3a162d323ee97
./scripts/install-linux.sh
export PATH="$HOME/.local/bin:$PATH"
gawai detect --guest x86_64
python3 -B native/lineage24/prepare.py --download
python3 -B scripts/make_enforcing_ramdisk.py
gawai doctor --guest x86_64
./scripts/smoke.sh
```

Install Rust before `install-linux.sh` if `cargo` is not already present. `install-linux.sh` builds and copies only `gawai` and `gawai-apk`; it does not install a system package or download media.

**Interactive use after media preparation:**

```sh
gawai run --guest x86_64 --display
```

**Expected verification:** `detect` reports `accel=kvm` or `accel=tcg`; a full smoke must print `SMOKE PASS`, prove `sys.boot_completed=1`, reach localhost ADB, install `dev.gawai.smoke`, and shut down. Inspect `run-smoke/serial.log`, `detect.txt`, and `qemu.cmd`. The default interactive command must have no NIC, no shared folders, and no ADB forward.

**Current blocker:** the pinned x86_64 live guest is blocked before Home by the SurfaceFlinger/OpenGL ES failure. Do not report the short CI `gawai smoke` QEMU start as a guest pass.

**Rollback/safety:** `install-linux.sh` has no package-manager lifecycle. Close the guest, preserve or move `~/.local/bin/gawai` and `~/.local/bin/gawai-apk`, and keep `~/.local/share/gawai/` for data recovery. A future `.deb`/`.tar.gz` must be tested separately for install, upgrade, and removal.

### Linux ARM64 — native host still unverified

**Prerequisites:** native aarch64 Linux; Python 3; Rust; curl; `qemu-system-arm`; AAVMF or `qemu-efi-aarch64`; `qemu-utils`/`qemu-img`; adb; `debugfs`/e2fsprogs; dosfstools/mtools for preparation tests; smoke APK tools and JDK; roughly 25–30 GiB free. KVM is used only when `/dev/kvm` is usable; otherwise TCG is slow.

**Install/build, prepare, and smoke:**

```sh
sudo apt-get update
sudo apt-get install -y qemu-system-arm qemu-efi-aarch64 qemu-utils adb \
  python3 curl dosfstools mtools e2fsprogs aapt apksigner zipalign \
  default-jdk-headless openssl build-essential
git clone https://github.com/Maftuuh1922/Gawai.git
cd Gawai
git checkout b2f5aa8257e5b44749d3e427764322bc9fa872c5
./scripts/install-linux.sh
export PATH="$HOME/.local/bin:$PATH"
python3 -B native/lineage24/prepare_arm64.py --download
GW_SMOKE_TIMEOUT=3600 GW_HOME_TIMEOUT=600 ./scripts/smoke_arm64.sh
```

**Interactive use, offline by default:**

```sh
gawai run --guest aarch64 --display
```

**Expected verification:** `detect` reports `guest=aarch64` and `accel=kvm` or `accel=tcg`; smoke must print `SMOKE PASS`, reject `FallbackHome`, resume/focus `com.android.launcher3` QuickstepLauncher, report `Enforcing`, and install `dev.gawai.smoke`. Evidence belongs in `run-smoke-arm64/`.

**Current blocker:** the full Home/ADB/APK pass at `0972b6a465191deb1b730f9cc880a70a4e1b8d5e` was on Linux x86_64 TCG. Native aarch64 and native KVM remain untested, despite the green native-runner build/short-smoke job.

**Rollback/safety:** smoke boots writable copies under `run-smoke-arm64/session/`; the prepared golden disks under `~/.local/share/gawai/native/lineage24/arm64/` are intended to stay unchanged. Preserve both directories. Re-check golden media with `python3 -B native/lineage24/prepare_arm64.py --verify`. Binary rollback is the same as Linux x86_64; package lifecycle is still unverified.

### Windows x86_64 — source/developer preview

**Prerequisites:** Windows 10 2004+ or Windows 11 x86_64; Rust MSVC toolchain; Python 3; QEMU for Windows; about 12 GiB free. Full smoke also needs adb, a JDK (`keytool`), and Android `aapt`/`zipalign`/`apksigner`. QEMU is GPL-2.0 and is not bundled in the Gawai ZIP.

**Install/build and prepare:**

```powershell
git clone https://github.com/Maftuuh1922/Gawai.git
cd Gawai
git checkout 8b1eeb813128c6ed5f1900a93b39c86c5c593fff
.\scripts\install-windows.ps1 -InstallQemu
.\scripts\test.ps1
.\target\release\gawai.exe detect --guest x86_64
$env:GW_MEDIA_ROOT = "$env:LOCALAPPDATA\Gawai\native\lineage24"
python -B native\lineage24\prepare.py --download
python -B scripts\make_enforcing_ramdisk.py
.\target\release\gawai.exe doctor --guest x86_64
.\scripts\smoke.ps1
```

`install-windows.ps1` copies `gawai.exe` and `gawai-apk.exe` to `%LOCALAPPDATA%\Gawai\bin` and adds that directory to the user PATH. Open a new terminal if you want to use `gawai` by name.

**Interactive use, offline by default:**

```powershell
$env:GW_MEDIA_ROOT = "$env:LOCALAPPDATA\Gawai\native\lineage24"
.\target\release\gawai.exe run --guest x86_64 --display
```

**Optional WHPX setup, Administrator PowerShell, then reboot:**

```powershell
DISM /online /Enable-Feature /FeatureName:HypervisorPlatform /All
```

To force the software fallback in a test terminal:

```powershell
$env:GW_ACCEL = "tcg"
.\target\release\gawai.exe detect --guest x86_64
```

**Portable ZIP, using the existing packager:**

```powershell
.\scripts\package-windows.ps1
```

The output is `dist\gawai-windows-x86_64.zip`. It contains Gawai only: no QEMU, Android images, MSI, or Authenticode signature.

**Expected verification:** `detect` reports `os=windows arch=x86_64` and `accel=whpx` or `accel=tcg`; full smoke must print `SMOKE PASS`, reach Home/boot completion, connect ADB only on `127.0.0.1:5555`, install `dev.gawai.smoke`, and shut down. Preserve `run-smoke\serial.log`, `serial.err`, `detect.txt`, and `qemu.cmd`.

**Current blocker:** current CI reaches SeaBIOS/kernel serial only. WHPX, Home, ADB, APK install, and a real-PC portable-ZIP smoke are untested. Do not treat an unsigned ZIP or a SmartScreen warning as a signature.

**Rollback/safety:** close QEMU before changing files. Preserve or move the two executables in `%LOCALAPPDATA%\Gawai\bin`, remove only that Gawai PATH entry if rolling back, and keep `%LOCALAPPDATA%\Gawai\native\lineage24\` for recovery. A portable ZIP needs no uninstaller; move it aside after closing the guest. Revert the WHPX feature only if you enabled it solely for this test and after recording the prior system state.

### Evidence record required for each platform

Use one record per Git SHA and session; do not mix old and new logs:

```text
Git SHA:
Host model / architecture:
OS version:
Accelerator (KVM / WHPX / HVF / VZ / TCG):
Guest architecture and media SHA-256:
Exact commands:
Visible Home launcher:
SELinux (must be Enforcing):
ADB state and binding (default must be offline):
Sample APK install result:
Shutdown/restart result:
Serial/log paths:
Artifact path, SHA-256, and signature status:
Rollback result:
```

### HANDOFF REQUESTS — release / qa-docs / Hermes

Status date: 2026-12-31, after fresh refs and GitHub metadata inspection. These are requests only; `release.md` and `qa-docs.md` were not edited.

| Handoff | Request | Status |
| --- | --- | --- |
| Release owner, via Hermes | Open the release PR from the existing `packaging/release/` work and `docs/RELEASE.md`; intake the existing Mac `.app`, Windows ZIP, and Linux binary/package layouts above. Confirm Mac bundle facts and Developer ID/notarization; final Windows ZIP SHA-256 plus Authenticode or explicit unsigned-preview policy and MSI decision; real Linux `.deb`/`.tar.gz` install/upgrade/removal evidence; trusted release-public-key policy; final `LICENSE`/`NOTICE` and provenance intake. | **PENDING.** No `gawai/release` branch or release PR was visible; `release.md` reports WIP and a fixture-only dry run. No public candidate. |
| QA/docs owner, via Hermes | Open the PR for `tests/e2e/`, `docs/user/`, and `CONTRIBUTING.md`; provide aligned English/Indonesian novice install/use pages; reconcile ARM64 and ADB wording in `docs/SUPPORT.md`; supply the same-session evidence form and clean-account install smoke for all five platforms. | **PENDING.** No `gawai/qa-docs` branch or QA PR was visible; `qa-docs.md` reports WIP only. |
| Hermes device-lab coordinator | Run the current heads on physical Intel Mac (`02ed117`), real Windows x86_64 with WHPX and TCG (`8b1eeb8`), native Linux aarch64 with KVM and TCG (`b2f5aa8`), and M-series VZ ARM64 (`b2f5aa8`). Post full SHA, host/OS, media hashes, serial logs, Home/ADB/APK/shutdown results, and rollback outcome to the device/owner notes. | **PENDING.** `mac-device.md` records a mixed `fe7d8a9` Intel run; current `02ed117`, Windows WHPX, native aarch64, and M-series remain outstanding. |
| Security/network-adb owners | Remove or reject `audit=0`, `mitigations=off`, `GW_ISO_BOOT=1`, and insecure ADB overrides; define and verify authenticated, opt-in ADB policy; review final media pins and enforcing evidence. | **PENDING.** No completed security/network PR was visible; current smoke is not authenticated-ADB evidence. |

### Release go/no-go checklist

| Gate | Required evidence | Current result |
| --- | --- | --- |
| Security / SELinux | No permissive/ISO fallback or audit/mitigation opt-outs; enforcing evidence for the same media and host SHA; security sign-off. | **FAIL** — overrides remain and x86_64 Home is blocked. |
| Authenticated ADB policy | Offline default; reviewed opt-in transport; authenticated adbd evidence; no automatic authorization or public bind. | **FAIL** — smoke uses insecure adbd on loopback. |
| Artifact signatures / hashes | Mac Developer ID + notarization; Windows signature decision and final checksum; Linux package hashes/signature policy; published SHA-256 file. | **FAIL** — only an unsigned CI ZIP and artifact-archive digest exist. |
| Licenses / provenance | `LICENSE`/`NOTICE` in every artifact; upstream media licenses and hashes; QEMU dependency handling; no unlicensed image redistribution. | **PARTIAL** — source notices exist; final artifact/provenance intake pending. |
| CI | Green checks on the final integrated candidate, not only separate PR heads; release workflow reviewed. | **PARTIAL** — all four heads are green; no integrated release candidate. |
| Install smoke | Clean-account install, first run, upgrade/rollback on each shipped platform; Linux package lifecycle; Windows ZIP smoke. | **FAIL** — not run end to end. |
| Docs | Release notes, accurate support matrix, English/Indonesian beginner guides, known limitations, verification and rollback steps. | **FAIL** — release/QA handoffs pending and support wording conflicts. |
| Device matrix | Same-SHA Intel Mac, Apple Silicon, Linux x86_64, Linux ARM64, and Windows x86_64 results with visible Home and shutdown. | **FAIL** — only partial/older or non-native evidence. |
| Review / integration | PR reviews, integration commit, release candidate tag, and owner sign-offs. | **FAIL** — PRs open; no review decision or release candidate. |

### Go/no-go conclusion

**NO-GO for a public or signed Gawai v0.1 preview at the inspected heads.** The source tree is suitable only for a clearly labelled **developer/source preview** with the blockers above disclosed; it is not a supported installer release.

A GO requires all of the following on one integrated candidate:

1. Security and authenticated-ADB gates closed with SELinux enforcing.
2. Full same-SHA Home → sample-APK → shutdown evidence for all five platform rows, including real Windows/WHPX, native aarch64, and M-series VZ.
3. Release-owner artifact intake, signatures/checksums, license/provenance review, and Linux lifecycle smoke.
4. QA/docs PR integrated with accurate per-platform novice instructions and rollback notes.
5. Green final CI, recorded reviews, and release/QA/device-lab sign-offs.

## Monitoring log and next actions

| UTC check | `collab/notes` | PR #1 / #2 / #3 / #4 heads | Action |
| --- | --- | --- | --- |
| 2026-12-31 10:26 | `2e0e88599906064f746ac671ed65eec0ccb756f7` | `0e35c9e` / `8b1eeb8` / `980473f` / `b2f5aa8` | Read all 15 notes; delegated four areas; built local integration branch. |
| 2026-12-31 10:38 | `374f9a506ba90739de5053229f16d3430bfe8c28` | unchanged | Re-read new `mac-device.md`; added the `fe7d8a9` Intel device evidence and its failures to the coordinator snapshot. |
| 2026-12-31 10:47 | `374f9a506ba90739de5053229f16d3430bfe8c28` | unchanged | No PR update required; integration head remains `7de0432`. Publication still blocked by missing `workflow` scope. |
| 2026-12-31 10:56 | `5ee8e3b68fbace22fbbe338b8a270bdf000252a3` | #1 `0e35c9e` / #2 `8b1eeb8` / #3 `02ed117` / #4 `b2f5aa8`; new #5 `92ed1e8` | Merged PR #3 update into local integration head `dbce241`; recorded PR #5 x86_64 smoke evidence without merging it outside the approved #1–#4 scope. |
| 2026-12-31 11:01 | `6eb65fd1019e096b9494c368f80287f6ef8b6e2a` | unchanged | Confirmed `workflow` scope, audited 29 commits, pushed `integration/preview-1`, and opened draft PR #6. CI running. |
| 2026-12-31 11:14 | `6eb65fd1019e096b9494c368f80287f6ef8b6e2a` | unchanged | PR #6 CI completed: all eight checks passed in push run `52953572530` and PR run `52953626815`. |
| 2026-12-31 11:32 | `0e6d2d0012cd78a40093c9183f255cb3dcb14e3d` | unchanged; PR #5 approved | Read owner instruction to include PR #5; merged `92ed1e8` with five conflict resolutions and created merge commit `747f024`. |
| 2026-12-31 11:45 | `0e6d2d0012cd78a40093c9183f255cb3dcb14e3d` | unchanged | Pushed `747f024`, updated PR #6 body, and confirmed all eight CI checks passed in push run `52957327770` and PR run `52957336519`. |
| 2026-12-31 13:06 | `b3389b216baab3fea30545bff49a679b1a26d0b9` | unchanged | Owner reassigned the Mac disk-safety fix to the device lab. Integration work stopped; uncommitted local edits were discarded; head remains `747f024`. |
| 2026-12-31 13:32 | `6d1e760aa5240139c279d1891e1c42c61d9becba` | unchanged | Device lab pushed disk-safety follow-up `8f6f772`; fast-forwarded integration worktree, audited identity/diff, and confirmed all eight CI checks passed in push run `52971299590` and PR run `52971305607`. Live Mac menu tests remain pending. |

Next actions, in order:

1. Keep PR #6 in draft until the owner reviews the open findings and decides whether to merge.
2. Do not treat green integrated CI as device/Home verification; the platform evidence limits below still apply.
3. Address review findings H1–H5 before any merge/release decision; keep the integration PR draft until the owner decides.
4. Hermes retests Cadangkan, Pulihkan, and Reset only on an isolated lab disk at `8f6f772`, then runs the same-SHA integrated Linux x86_64 full smoke when available.
5. Release/qa-docs owners complete the handoffs listed above; re-check `collab/notes` every 20–30 minutes while this session is active.
