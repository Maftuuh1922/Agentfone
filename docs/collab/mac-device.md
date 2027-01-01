# Intel Mac device lab · Gawai Phone

## 2026-12-31 09:00 UTC · separate host build checks

- Physical x86_64 Mac, macOS 26.7.5 (25G450). Single VZ VM only; no OS security changes. No Android performance numbers from these builds. Local credentials and unsigned guest media are not part of the report.
- PR #1 `b68a3b6cb64acb008295b29deeb068ed7eb3b328`: clean `git archive` plus the existing hash-matched `phone-out/generic_init`, prepared local VZ media, and the three pinned GPS APKs in their `out` paths. From source root `export PATH="$HOME/.cargo/bin:$PATH"; GW_PREVIEW_DEST="$PWD/Phone.app" /bin/bash native/lineage24/enforcing/devfix/preview.sh` passed 33 tests, link, USB x4 (preflight), all 18 read-only profiles, `codesign --verify --strict Phone.app`. Executable SHA-256 `5780be0b08aaf9a5d0c5e62cd9c6da7ff11b1c50b77b29777a72ecda02a9a471`. Build only, not a fresh install or Android verification. `CFFIXED_USER_HOME="$probe" HOME="$probe" ./Phone.app/Contents/MacOS/GawaiPreview --check` gave 65 with missing media and validated 360x640/3 CPU/2048 MiB with APFS clones, zero NIC/shares. Original writable disk was closed, cloned with `cp -c`, and inode separation checked before testing.
- PR #3 `7ac5de599d10f39b64c7e5f71b18668ebce30dea` same inputs: `GW_PREVIEW_NATIVE_ONLY=1 GW_PREVIEW_DEST="$PWD/Phone.app" /bin/bash native/lineage24/enforcing/devfix/preview.sh` passed 34 Python tests then failed before clang: `preview.sh: line 89: arch[@]: unbound variable`. No guest boot from that script. Mac owner: please handle stock bash empty array with nounset, e.g. use a non-empty native `-arch` pair. A universal build also needs a Rust archive for both architectures. Will check updated PR head separately.
- Windows PR #2 fetched; no WHPX hardware claimed here. Need a reviewed offline ADB transport and real provider consent before guest-side ADB and location checks. No other area files edited.

## 2026-12-31 10:32 UTC · PR #3 · Intel Mac retest — build passes, device checks mixed

**Tested SHA: `fe7d8a92c5206e1912ccafbd806c5937f9b89b8a`** (`cursor/macos-phone-host-3043`, detached clean source). This is the requested Bash 3.2 fix, not a result for the moving PR tip. Checklist: `mac.md` on `collab/notes` at `2e0e885`. No product code changed.

**Result:** stock Bash now builds and signs the app. Opening Files still costs more than a logical CPU at rest, even without USB. Recents, text paste, small-file USB and unattended shutdown did not meet the device criteria. Do not treat the build or the two boots as release approval.

### Build and test setup

Physical Intel i5-8250U, 4C/8T, 12 GiB, macOS 26.7.5 (25G450). Native AppKit + Virtualization.framework, 360 × 640 portrait, 3 vCPU, 2048 MiB, SELinux enforcing. One VM at a time. Clean `git archive` with the existing pinned local generic_init, GPS APK inputs and read-only media. Used separate bundle destinations and a closed-disk APFS clone, not the installed app. Commands from the source root (`$W` = private lab, `$D` = `native/lineage24/enforcing/devfix`):

```sh
git fetch origin cursor/macos-phone-host-3043
git checkout --detach fe7d8a92c5206e1912ccafbd806c5937f9b89b8a
git rev-parse HEAD
export PATH="$HOME/.cargo/bin:$PATH"
/bin/bash --version
./scripts/doctor.sh
GW_PREVIEW_REPLACE=1 GW_PREVIEW_NATIVE_ONLY=1 GW_PREVIEW_DEST="$W/Phone.app" /bin/bash "$D/preview.sh"
/bin/bash scripts/test_preview_nounset.sh
GW_PREVIEW_REPLACE=1 GW_PREVIEW_DEST="$W/Phone-universal.app" /bin/bash "$D/preview.sh"
for a in Phone Phone-universal; do
  lipo -info "$W/$a.app/Contents/MacOS/GawaiPreview"
  codesign --verify --strict "$W/$a.app"
done
b="$W/Phone.app/Contents/MacOS/GawaiPreview"
"$b" --check-host
# Only while no guest is running; lab contains a separate prepared media tree.
HOME="$W/lab" CFFIXED_USER_HOME="$W/lab" "$b" --check
HOME="$W/lab" CFFIXED_USER_HOME="$W/lab" "$b"
```

Filtered output, in order:

```text
GNU bash, version 3.2.57(1)-release (x86_64-apple-darwin25)
Ran 35 tests in 13.275s
OK
host=x86_64 vz_intel_guest=yes selinux=enforcing network=off
Validated 18 VZ profiles with read-only seed; no guest started.
preview nounset arch expansion OK under bash 3.2.57(1)-release
Ran 35 tests in 16.587s
OK
Validated 18 VZ profiles with read-only seed; no guest started.
validated: ISO ro, 0 NIC, 0 shares, phone-v1
profile 360x640, CPU=3, memory=2048 MiB
started window=3447
```

Doctor had no applicable blocker. No `arch[@]: unbound variable`. Both builds reached link and passed strict codesign verification. `lipo`: native **x86_64** (`a14bf08a91af39a41c02cb8bae20e29721e2ab204f30eb4bb6649f83fcda3f68`); default **x86_64 arm64** (`69bb13c2d0d6ed4e379d81c2795f4cb94b2699bedb0fb2576afcecc8760dfc7c`), SHA-256 of executables. Empty media home: check exited 65. Only the native binary ran the guest. Universal is build-only; no physical Apple Silicon result, notarization or distribution approval (21).

### 01 / 24 — CPU and memory, first boot only

All area workers stopped; no concurrent builds during sampling. Pre-boot `top -l 4 -s 4 -o cpu -n 5 -stats pid,command,cpu`, last three user/sys/idle percentages: `4.64/3.85/91.50`, `4.69/3.2/92.27`, `5.84/3.40/90.74`. This is the **whole host before boot**. The table uses `ps -ax -o pid=,pcpu=,rss=,comm=` for runner **51877** and `com.apple.Virtualization.VirtualMachine` **52111**, summed on a per-logical-CPU scale (100 = one core). `WindowServer` PID 202 is outside this sum. Ten consecutive observations ~1 s apart per row, 60 total. Peak = highest single process anywhere at a sample, not part of the mean calculation. RSS and physical footprint are separate medians in MiB, neither is the configured guest allocation.

Local sampler used the candidate `scripts/lineage_metrics.py` isolation and footprint routines with the staged paths. Each observation checked the runner, VZ ISO and data, exclusive lock holder, data size and distinct inode, build process names and `lsof -nP -a -p 52111 -Fn` count of `package.img` (0/1). Idle screens checked at both ends. No guest process profiler: the hot host PID does **not** identify a hot Android service.

| Start UTC | USB | Foreground | Mean CPU % | Median % | Mean runner + VZ | RSS | Footprint | Peak PID / % |
|---|---:|---|---:|---:|---:|---:|---:|---:|
| 09:37:35 | 0 | Home | 11.58 | 3.00 | 0.05 + 11.53 | 3292.43 | 2078.76 | 52111 / 85.4 |
| 09:39:38 | 0 | Files / Recent | 123.41 | 123.75 | 0.00 + 123.41 | 3302.58 | 2085.95 | 52111 / 125.4 |
| 09:44:52 | 0 | Files / scroll¹ | 160.04 | 161.60 | 1.69 + 158.35 | 3307.03 | 2086.25 | 52111 / 205.7 |
| 09:49:42 | 1 | Home | 3.42 | 3.35 | 0.00 + 3.42 | 3323.71 | 2091.73 | 202 / 55.7 |
| 09:50:36 | 1 | Files / Recent | 187.63 | 187.65 | 0.00 + 187.63 | 3329.16 | 2092.69 | 52111 / 189.9 |
| 10:01:15 | 1 | Files / scroll¹ | 201.02 | 196.60 | 2.13 + 198.89 | 3290.92 | 2093.12 | 52111 / 231.9 |

¹ Files → Recent had no file list to scroll. This is **horizontal scrolling of its filter row**, not vertical file-list scrolling or a hardware trackpad test. Alternating ~500 ms drags between x=55 and 300 at y=149 with 0.9 s gaps. Used indices 11–20 inclusive, starting at the first visible filter displacement in each capture series, not selected by CPU. USB-on repeat followed a visit to GAWAI and showed the empty-state illustration. Frame capture during scroll adds work. Rejected `scroll0` (eight identical PNGs) and USB `dragB` (StepCode PID 57057 reached 202.6% during the window). The repeat peaked externally at WindowServer 83.7%. A single ordered run cannot isolate a USB effect.

```text
home0   3.7 2.4 4.2 3.2 2.5 2.8 2.7 2.6 85.9 5.8
files0  125.4 122.3 123.9 121.1 123.8 123.7 125.1 121.6 124.9 122.3
dragA   165.6 168.5 135.3 208.8 137.5 184.8 144.3 157.6 169.0 129.0
home1   3.6 3.4 3.7 2.9 3.4 3.3 3.0 3.2 4.6 3.1
files1  186.9 187.7 187.6 184.8 189.9 189.7 187.4 187.9 186.4 188.0
dragC   213.5 185.6 194.7 233.9 185.1 218.7 188.2 200.3 191.7 198.5
```

Home's no-USB spike is retained. After returning to Home, opening Gallery and Settings, then re-entering Files without USB, CPU was still **139.73%** (10 samples, RSS 3421.88, footprint 2097.03). Separate Files pause/resume controls without USB: `guest paused` → 0.00%, RSS 3304.26, footprint 2086.13; `guest resumed` → 129.80%, RSS 3304.52, footprint 2086.15 (3 samples each). Pause stopped CPU use, not the allocation.

### Device checklist — observed behavior and limits

- **04 Session:** Launcher, drawer, Gallery, Settings and Files visibly opened and accepted input. Back from Gallery returned Home. One first-stage start before the requested shutdown. No visible ANR, unexpected restart or `ANR in`, kernel panic or fatal-signal marker in that pre-shutdown serial segment. Not a soak test or full logcat audit. Nonzero oneshot exits including `fbkeyboard` and `misctrl`, three untracked `pbtombstone` status-1 exits and AVCs remain. SELinux entered enforcing; no subsequent downgrade seen. No policy edits.
- **05 Recents — FAIL:** Settings → Home → Files → rail Recents moved focus to the drawer button, not a card list. ⌘2 also left Files visible. Cannot select the previous card. Inspect Option-Tab delivery in `recent:`. Separately, `Setelan Android` from Files led to Home; the drawer's Settings icon worked.
- **06 / 07 Pointer and scroll — PARTIAL:** contrast pointer visible; taps, app drawer, drags, menu, focus changes, rail resize and pause/resume worked. Settings moved from the System section to Notifications with a keyboard-backed scroll; the GPS Test form scrolled by drag on boot 2. Wheel-volume off. Four-corner accuracy, free resizing, real mouse wheel and trackpad inertia still need physical input. No vertical Files list claim.
- **08 / 26 Wake and typing:** quick individual `g w a i` keys → wake button → `x` yielded `gwaix`, no inserted space or stuck Shift. Wake also brought the ambient clock to the lock screen. Keep-awake + testing on: `pmset -g assertions` showed PID 51877 `PreventUserIdleDisplaySleep` / `Gawai Phone testing`; both off: assertion gone. Guest timeout was not changed. Full shortcut isolation remains unverified.
- **15 Flutter:** the dialog requires localhost ADB for hot reload. `lsof -nP -a -p 51877,52111 -iTCP -sTCP:LISTEN` returned no rows at the checks. Offline host behavior only, not a Flutter or ADB session.
- **17 Close — FAIL for unattended exit; manual shutdown/relaunch PASS:** no USB attached. Normal close showed `Mematikan Android…`, then the phone entered the ambient clock and the title returned to `Siap`. After the 20 s prompt and `Tunggu`, the sheet said `Android belum berhenti. Jendela tetap terbuka.` No force stop. Used Android Quick Settings → Power off; after VZ exited, the host still showed `Siap` until closed. Reopened the same isolated disk only after both processes exited. Boot 2: runner 65763, VZ 65850, window 4083, same 3-core portrait profile. Home responded; pre-existing Gawai GPS Monitor and GPS Test both opened, without reinstall, permission changes or simulation. Shut down from Android again and closed the host. Close during the short active copy was not verified; inspect `applicationShouldTerminate:` vs the busy check in the window-close path.
- **18 Lock and storage — PASS:** the lab lock already failed nonblocking acquisition. A second app open (PID 62256) showed `Periksa apakah sesi lain masih aktif.` No second VZ helper appeared. The same 2147483648-byte lab disk survived both boots. No restore/reset performed. The lab home isolated media but not all macOS defaults: removed only test-added Gawai toggle/panel keys after exit; original profile values and 107-byte preferences size verified. Installed executable SHA-256 unchanged.
- **25 / 27:** no two-core or landscape guest run; retained the required 360 × 640, 3 vCPU, 2048 MiB profile for both boots. The 18 read-only profile validations are not boot tests.
- **28 Navigation — PARTIAL:** ⌘B did not visibly collapse the rail with the injected shortcut. Corresponding menu action reduced the window width 407 → 351, title button restored 407. Settings panel opened; physical ⌘, focus handoff still to check.
- **29 Auto-pause:** default minimize logged pause and restore logged resume. With testing + keep-awake enabled, a 22 s minimize produced no new pause and the VZ process was active. No GPS continuity claim.
- **30 APK USB — PASS for transport:** sent the bundled GPS Test APK. Host said `USB terpasang`, VZ held one read-only `package.img`, Files → GAWAI showed `INSTALL.APK` (16.80 kB). Eject → `USB dilepas`, no open package image. Did not install.
- **31 Clipboard — FAIL:** `Tempel teks ke Android` with disposable ASCII `test42` appended `aaaaaa` in Settings search. `preview.m:780` emits key code 0 for every printable character. Check scancode and modifier mapping. Clipboard was empty before and after.
- **31 Small file — FAIL:** cancel left zero package images. Sending a 24-byte test TXT showed the APK-style success dialog. VZ did open a 53760-byte read-only disk. `TRANSFERTXT` and exact payload verified at the host, but Files listed only Recent / Downloads / Trash, not GAWAI. BPB total-sector fields at offsets 19 and 32 were **both zero**, vs 105 actual sectors. `writeTransferImage` computes a total but does not serialize those fields; its 4000 × 8 × 512 guard also caps data at 16384000 bytes despite the 32 MiB prompt. Mac/storage: reuse the known-good APK volume layout and test guest mount and file read, not just attachment. Ejected successfully.
- **32 Audio:** virtio-sound driver loaded. Speaker output not confirmed by a listener. No microphone enabled.
- **33 / 34 Diagnostics and space — PASS:** menu screenshot produced a readable 351 × 624 guest PNG, not a black frame. Diagnostics showed the serial path, boot state, x86_64 and filtered AVC excerpt (first line truncated). Settings showed 2.00 GiB session disk and 56.52 GiB Mac free at inspection.
- **37–40:** device dialog lists camera, Bluetooth and biometrics as unavailable. No snapshot or split install claimed.

### Filtered serial evidence (seconds on guest clock)

`serial.log` appended across launches. Preserved the first 544823 bytes and verified the exact prefix before reading the boot-2 suffix. These are boot action times, not stopwatch-to-Home or first-click latency.

```text
boot 1
   1.133081 generic_init: generic init first stage started!
   3.259833 generic_init: Loaded kernel module /vendor_dlkm/lib/modules/virtio_snd.ko
   8.710709 enforcing=1 old_enforcing=0
  11.517031 avc: denied { read write } comm="vold" name="loop3" ... permissive=0
  15.641162 input: tablet2multitouch
  84.870508 init: processing action (sys.boot_completed=1) from (/system/etc/init/hw/init.rc:1288)
 867.169569 [sda] Write Protect is on
 867.202590 sda: sda1
2439.497352 [sda] 105 512-byte logical blocks
2439.499258 [sda] Write Protect is on
2439.538013 sda:
2787.173286 init: Received sys.powerctl='shutdown,userrequested'
2789.199300 init: powerctl_shutdown_time_ms:1981:0
boot 2
   1.831562 generic_init: generic init first stage started!
   9.914074 enforcing=1 old_enforcing=0
 139.227518 init: processing action (sys.boot_completed=1) from (/system/etc/init/hw/init.rc:1288)
 449.048447 init: powerctl_shutdown_time_ms:2849:0
```

### Private evidence index

Window-only screenshots and samples delivered separately to the owner, not committed to the source tree. `dragA-strip` and `dragC-strip` are time ordered in two columns, left to right. Raw serial, personal paths, file pickers, APKs and guest media excluded. Selected SHA-256 checksums:

```text
466ddac98c7fe466be7059155acbfa1c9d107b2192d132c6c29683d5af5372e4  cpu60.csv
dbd8e4d27324b7e5994bcd45b448685468efdedc4c8e0d111787e18a09fc7048  apk.png
7dc9abf602ccd027c93da0ba34ba3d0372dcbbc20d8011f34b4f42da6b7c45db  filetest.png
604a15da8f9627abc11674f48ddc373b43fe51fab32ac07b0eac634fd99a3db7  paste1.png
d7ec2f23e2be38c24782d8f22698ca576e6855134db8cb2798c9ce8987d62093  dragA-strip.png
d5374e8d533307608d357383780a7eae1a843c99a19e9ea27448b3688367c5c8  dragC-strip.png
5be8c42117a30e908e297638002c24c63225e80021ad76b334447dcf6ff359d3  recentkey.png
fa0e45ec7acf261f6b35f177512f37c978e71ed93bb4bd50b014adf17ee99c53  menu1.png
2fad20faafe62f4b8e02228552621aa5b6db02d612028c217f435deaf80ccb35  closing.png
4f070494c652348d892e2904a01c88f4005d5d82709a0b1173cf4a019331f8cf  locked.png
6c0792d3eacf36a6f1d6df6876c10b22cf50dcedac7cc3935488d7322a309d72  still.png
89dfcd705216e2f841affb48abe220da102cfc34e29841fcf9ac8469819cd546  rebootHome.png
```

## 2026-12-31 12:39 UTC — PR #3 Intel retest · `02ed11776a83122edd62b16c54fa81a6634fbb90`

Pinned `refs/pull/3/head` at checkout; checklist `mac.md` at `f86a842`. No product edits. Separate APFS copy of the closed lab disk (2 GiB, inode 3991018), not the installed disk. No backup, restore or reset actions. Other area workers stopped.

1. **PASS — native build/signature/host.** Intel macOS 26.7.5, Bash 3.2.57. `git archive HEAD` plus pinned local build inputs, `./scripts/doctor.sh`, `GW_PREVIEW_REPLACE=1 GW_PREVIEW_NATIVE_ONLY=1 GW_PREVIEW_DEST="$W/Phone.app" /bin/bash native/lineage24/enforcing/devfix/preview.sh` → `Ran 35 tests in 11.247s`, `OK`. `/bin/bash scripts/test_preview_nounset.sh` passed. `codesign --verify --strict --verbose Phone.app` passed; `lipo -info` x86_64. Executable SHA-256 `e311e907d53ebc12d65af64a59b0086bb21c543c1d09ebf4941f95362e2655be`. `--check-host`: `host=x86_64 vz_intel_guest=yes selinux=enforcing network=off`. `HOME="$W/lab" CFFIXED_USER_HOME="$W/lab" "$W/Phone.app/Contents/MacOS/GawaiPreview" --check`: ISO ro, 0 NIC, 0 shares, phone-v1, 360×640, 3 vCPU, 2048 MiB.

**Pre-boot checkpoint:** session locked (`loginwindow`), no VM started. `top -l 4 -s 3 -o cpu -n 5 -stats pid,command,cpu` final three host user/sys/idle (%) `6.90/5.28/87.81`, `6.99/4.48/88.52`, `8.16/5.6/86.77`. WindowServer and WallpaperAerials active. Not a guest measurement. Items 2–8 pending an unlocked desktop and quiet baseline; no prior guest results reused.

## 2026-12-31 12:57 UTC · PR #6 · Intel Mac pre-boot — PARTIAL

`integration/preview-1` and `refs/pull/6/head` both resolved to `747f0245a26ec8bdea4836632cbebff302030c28` before and after testing. Detached lab worktree, clean `git archive HEAD` export with local generic_init and GPS inputs, separate home, media copies and destination. Primary Android data disk not used: inode, size, mtime and ctime matched before/after. Desktop locked; no VM started. No results imported from PR #3.

- **PASS — native build.** From the export, with `HOME` and `CFFIXED_USER_HOME` pointing to the lab, `GW_PREVIEW_NATIVE_ONLY=1 GW_PREVIEW_DEST="$W/Phone.app" /bin/bash native/lineage24/enforcing/devfix/preview.sh` exited 0. 35 tests OK; 18 read-only VZ profile validations, including 360×640, 3 vCPU, 2048 MiB. Not guest boots.
- **PASS — host.** `codesign --verify --strict --verbose "$W/Phone.app"`, `lipo -info` x86_64; `GawaiPreview --check-host` → `host=x86_64 vz_intel_guest=yes selinux=enforcing network=off`. Executable SHA-256 `1226e3984d3e6f548ec95754f0970fbc243310cc75b4fbd76eef2c95187c7fac`.
- **PASS — test command; PARTIAL — coverage.** `CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=1 ./scripts/test.sh` exited 0 (JDK 21). Python 27 with 3 skipped, then 33 OK; Java route, fix and playback checks, Mac chord/USB pause/cursor harness, Bash 3.2.57 nounset regression and 7 Rust tests passed. `cd scripts && python3 -B -m unittest -v test_prepare_arm64` confirmed missing mkfs.vfat/mcopy and mkfs.ext4/debugfs. No physical ARM result.

### Unlocked desktop checklist — PARTIAL means not run, not a device pass

Re-fetch both refs, rebuild and repeat offline checks if changed. Record the actual run SHA. Stop other work, confirm no other guest/build, host idle >90% in three samples, isolated lab disk and lock. One enforcing, offline Intel guest at a time. Verify visible Home and input before measuring.

| Item | Status | Required evidence |
|---|---|---|
| Files CPU | PARTIAL | 10 samples each at Home, Files idle and visibly scrolling, each without and with USB. Record mean/median, hottest process, RSS and footprint. Separate filter motion from list scroll. |
| Recents | PARTIAL | Rail and ⌘2 separately show overview; select a prior card. |
| Clipboard | PARTIAL | Paste test42 into an empty search field; check exact text without overwriting personal clipboard data. |
| File USB | PARTIAL | Cancel leaves no attachment. Read small TXT in Files → GAWAI, check 20 MiB transfer separately and eject. |
| Close | PARTIAL | Without USB, normal window close must stop Android and close the window unattended. Check serial, process exit and clean reopen. No forced stop. |
| ⌘B | PARTIAL | Collapse and restore rail using keyboard; verify geometry. |
| Android Settings | PARTIAL | From Files, Setelan Android must open Settings, not Home. |
| Cadangkan data… | PARTIAL | Blocked; no invocation. |
| Pulihkan cadangan… | PARTIAL | Blocked; no invocation. |
| Reset data… | PARTIAL | Blocked; no invocation. |

The last three require a verified fix in the tested revision AND explicit confirmation in `integration.md` (not confirmed at notes `3602f0f`). Only use a disposable lab disk with independently verified paths, no aliases to primary storage, and a test marker. If isolation is uncertain, leave them blocked.

## 2026-12-31 13:22 UTC — PR #6 · Mac disk safety (host only)

`integration/preview-1` · `8f6f77282dc28f789700f2b374aae761c736e082` (parent `747f024`). Pushed normally; PR #6 remains open, draft, unmerged.

- **PASS — copyDisk:** stage beside destination, check clone, permissions and size, use ordinary copy + fsync when cloning is unsupported, then publish by atomic rename. Failure injection includes ENOSPC and checks the old bytes survive.
- **PASS — Cadangkan data… (fixture):** stopped only. Stage the new backup before rotating the old primary to `data-backup.prev.img`. Injected EIO on final rename reproduced loss of the previous generation before the fix. Now rollback preserves both; if rollback itself fails, retain the rescue copy and display its path. Individual renames are atomic, not a crash-atomic transaction across both names.
- **PASS — Pulihkan cadangan… (fixture):** stopped only; failed safety copy aborts replacement.
- **PASS — Reset data… (fixture):** stopped only; failed safety copy aborts replacement. Running and Paused rejected for all three. Dialogs report actual outcomes.
- **PASS — Intel host:** clean index export, isolated HOME, `./scripts/test.sh` exit 0 (27 Python incl. 3 ARM tooling skips, 33 Python OK, 7 Rust passed, `Disk replacement checks OK`). `GW_PREVIEW_NATIVE_ONLY=1 GW_PREVIEW_DEST="$PWD/Phone.app" /bin/bash native/lineage24/enforcing/devfix/preview.sh` passed 35 tests and 18 read-only profile validations. `codesign --verify --strict Phone.app` and `Phone.app/Contents/MacOS/GawaiPreview --check-host` passed, x86_64, enforcing, network off. Primary disk inode, size, mtime and ctime unchanged.

| CI check | push `52971299590` | pull_request `52971305607` |
|---|---|---|
| `linux-arm64` | PASS | PASS |
| `linux-arm64-tcg` | PASS | PASS |
| `linux-qemu` | PASS | PASS |
| `macos-compile` | PASS | PASS |
| `macos-phone` | PASS | PASS |
| `portable` | PASS | PASS |
| `windows-build` | PASS | PASS |
| `windows-tcg-boot` | PASS | PASS |

**PARTIAL — physical Android:** console locked, no local VM started. Backup, restore and reset each remain untested in the live UI. Integration owner: please record this SHA in `integration.md` before lab menu testing. Use only a separate disposable disk with marker and verified paths after unlock. Files CPU, Recents, clipboard paste, small USB file, unattended close, ⌘B and Android Settings from Files also await the same-revision device run.

### 2027-01-01 06:36 UTC — #12, PR #6 Intel storage tests (PARTIAL)

Branch `integration/preview-1` and PR head both `8f6f77282dc28f789700f2b374aae761c736e082`. Integration handoff confirmed. No active benchmark process or VM detected. Before building, took the existing preview.lock exclusively with no guest or open disk, copied the stopped owner's 2 GiB disk and preferences to a fresh private backup directory (independent ordinary copies, fsync, read-only files, separate inodes). Verified SHA-256 locally and compared both originals byte-for-byte again after tests. No owner media, paths, keys or logs uploaded.

| Check | Result | Evidence |
|---|---|---|
| Intel build and signing | PASS | Clean `git archive` export, isolated HOME and CFFIXED_USER_HOME, `GW_PREVIEW_NATIVE_ONLY=1 GW_PREVIEW_DEST="$W/Phone.app" /bin/bash native/lineage24/enforcing/devfix/preview.sh`, 35 tests and 18 read-only profiles. `codesign --verify --strict "$W/Phone.app"`, `GawaiPreview --check-host`: x86_64, enforcing, network off. Binary SHA-256 `ee3efd8b67a0aa0e25901494323c3ca37376b51e489b360b9bb197be4cbc2a33`. |
| Regression suite | PASS with skips | `./scripts/test.sh` exit 0, Python 27 incl. 3 skips and 33 pass; Rust 7 pass; `Disk replacement checks OK`. |
| 2 GiB backup | PASS, host only | Separate APFS seed clone, marker A at offset 1048576. `Cadangan siap`, `cmp` identical. |
| Mid-copy failure | PASS, host only | Changed session to B; forced clone ENOTSUP and a process-only 16 MiB RLIMIT_FSIZE, SIGXFSZ ignored. Real fcopyfile returned -1, errno 27 after 16777216 bytes. `Cadangan gagal`; session B and backup A byte-identical to controls, no temporary residue. No volume was filled. |
| Restore | PASS, host only | `Pemulihan selesai`; `cmp` session=A, data-before-restore=B. |
| Reset | PASS, host only | `Reset selesai`; `cmp` session=seed, data-before-reset=A, backup=A. |
| Android boot, guest file/setting/installed app, live menus, reboots and screenshot | NOT RUN | `top -l 4 -s 3 -o cpu -n 4 -stats pid,command,cpu` final user/sys/idle %: 27.19/13.16/59.63, 20.53/9.83/69.62, 23.41/10.84/65.74. WindowServer and Hermes Helper active. Below required >90% idle; no guest launched. |

Local `python3 check.py` invoked a scratch Objective-C harness importing unchanged preview.m with test_phone_ui.m DiskProbe, simulated Stopped state and confirmations. File operations were real; the raw marker fixture is **not** a boot disk. Do not infer Android persistence or menu usability. No source change. Use a distinct clean lab seed for live tests after the idle gate, never the fault fixture or owner backup.

### 2027-01-01 07:07 UTC — #12 Intel live pre-restore checkpoint (PARTIAL)

- PR #6 `8f6f77282dc28f789700f2b374aae761c736e082` unchanged. Closed **Token Monitor** via normal Quit only. Hid Hermes without quitting. No save prompt encountered. Left Chrome and Step Code alone (unsaved state unknown), Telegram active; no system, network, remote-access or terminal processes terminated. No other VM, build or benchmark detected. `top -l 4 -s 3 -o cpu -n 4 -stats pid,command,cpu` last three user/sys/idle percentages: 2.54/2.99/94.46, 2.38/1.80/95.80, 1.22/1.60/97.16.
- `HOME="$W/lab" CFFIXED_USER_HOME="$W/lab" "$W/Phone.app/Contents/MacOS/GawaiPreview" --check` then same without --check. 360×640, 3 cores, 2048 MiB, ISO read-only, 0 NIC, 0 shares. `lsof -nP -p 13352,13500` confirmed isolated lock and lab ISO and disk, not owner media. **Fresh seed**: prior host fault fixture was not a bootable restored Android session. Owner image inode, size and mtime unchanged.
- Serial `enforcing=1 old_enforcing=0`, boot completion action at guest 81.119525 s. System UI ANR → Wait; Skip → Home → drawer → Files. GAWAI volume lists GPSTEST.APK and MONITOR.APK. Copy to… returned to drawer; not proof of a file in Downloads. Bundled Monitor SHA-256 matched validMonitor. Android displayed its unknown-app installation warning. No consent or location permission granted. Guest left running for owner confirmation. No claim of restored state, reset or comparison.

### 2027-01-01 07:57 UTC — #12 live recovery on Intel, PR #6 8f6f77282dc28f789700f2b374aae761c736e082

Only the offline lab; same profile as above. Normal Quit: Token Monitor only. No concurrent build, other guest or reviewer during sampling. `python3 bootlog.py` in the isolated lab gated each relaunch via `top -l 4 -s 3 -o cpu -n 4 -stats pid,command,cpu` (discard initial snapshot), unlocked console and process checks, then exec of the staged Phone under lab HOME/CFFIXED_USER_HOME. Pre-restore-boot idle 96.30/97.35/96.59%; pre-reset-boot 95.94/97.18/97.39%. Serial enforcing, first sys.boot_completed actions in new segments at 76.424554 / 81.328949 guest seconds. System UI ANR on reset boot recovered with Wait, not a clean startup pass.

| Step | Verdict | Evidence |
|---|---|---|
| Stopped backup and restore menus | PASS | Live AX confirmation, separate 2 GiB inodes. `cmp data.img data-backup.img` identical after each, restored inode 4201430; safety copy 4201429. |
| Reboot restored Android | PASS | Bundled checksum-matched Monitor opened (task 25 vs 14 at backup), not monitoring. Calculator History task 26 shows 12 × 2,027 = 24,324. Settings Display shows 10 minutes. No GPS test. No request_install_packages override string found in restored user access.abx; not a recording of the toggle sequence. |
| File marker | PASS for app storage | Read-only ext4 inspection of backup and post-restore pre-reset safety image: Calculator Expressions.db 20,480 bytes, identical SHA-256 516a8fa884e5e1a31770226a154195f54c600ecb27385a8c63c9e38207c0bb51. No separate Downloads file proven. |
| Reset menu and reboot | PASS with ANR caveat | `cmp data.img ../seed.img` identical before launch (4202376); safety copy 4202375. Drawer without Monitor, no dev.gawai.receiver in /data/data, history empty before new input, timeout 1 minute. settings_system.xml 600000 → 60000 ms. |
| Interrupted copy | PARTIAL | Prior 16 MiB failure preserved both files byte-for-byte; separate synthetic fixture, not rebooted. No claim of a same-image recovery boot after fault. |
| Owner protection | PASS | After both workloads exited, `cmp` of primary data.img and preference plist against independent pre-test copies both returned 0. No guest left running. |

Lab-only evidence (SHA-256 prefixes): restored Android task snapshots from the stopped pre-reset safety image, then live Display: [monitor.jpg](mac-device/issue12-monitor.jpg) `6a5402c90382`, [history.jpg](mac-device/issue12-history.jpg) `74e1ad7ca4d1`, [timeout.png](mac-device/issue12-timeout.png) `d491e8861d7a`. Reset window captures: [default.png](mac-device/issue12-default.png) `472b94bce537`, [empty.png](mac-device/issue12-empty.png) `7273417815c7`, [drawer.png](mac-device/issue12-drawer.png) `458d7309af8d`. No disk or logs published. No change to PR #6 or #7.

## 2027-01-01 10:12 UTC — #14 step 1: macOS overlay only

`8f6f772` → `23b01870cbc828ea4ca9cec9d2af4fce4b76d492` on integration/preview-1. Removed the Aim view and cursor preference. Retained Back, scroll, key focus and existing preference tags. Reviewed tree `2d61254d104ced4ac015196aaf8cfe53f17852a6`. AppKit regression failed on the old host (“guest must not have a second host cursor”) and passed on the new host. UI harness: `clang -O2 -fobjc-arc -Wall -Wextra -Werror -framework QuartzCore -framework Cocoa -framework Virtualization -framework UniformTypeIdentifiers -framework IOKit -Wl,-dead_strip -I. -I"$PINS" test_phone_ui.m "$w/libdrop.a" -o "$w/test-ui"` then run with isolated HOME and CFFIXED_USER_HOME. Reused generated pins and generic_init from the matching lab baseline. `python3 -B -m unittest test_apk_disk test_phone_nodes test_phone_image test_vz_profile test_preview test_readiness test_mesa_disk test_probe_status test_trace test_ro test_disk`: 35 passed.

Identical offscreen TraceDisplay host harness at (80,120), calling pointAt: when available. [Before](mac-device/issue14-before.png) and [after](mac-device/issue14-after.png): 281 RGB pixels changed, confined to (78,518)–(98,543) exclusive. These are AppKit captures, not Android screenshots. They exclude the macOS system cursor. The existing lab guest logged Apple Inc. Virtual USB Digitizer (input1) and tablet2multitouch (input4); this does not identify the hover tool. Still need dumpsys input, live visual and touch checks, and timing with the demo guest stopped. PR #6 stays draft.

### 2027-01-01 — #14 Intel VZ direct touch PASS (functional only)

`b2ab96f930ad3bd55780830dfc2e5e528a9b6cf6`. Offline enforcing, isolated 360×640 / 3 vCPU / 2048 MiB. [CI](https://github.com/Maftuuh1922/Agentfone/actions/runs/53132839729) 8/8. 35 Python tests, AppKit harness and five host event checks passed. Clean index export compiled with the existing generated dependencies; `--check-host` and `--check` passed. Local diagnostic runners, not distributed binaries, queried `dumpsys input` via serial; no serial input added to the release host. Both runs used the same lab data disk across clean shutdowns. v2 showed `STYLUS_HOVER` after release with `distance=1`, despite `TOUCH_SCREEN`. v3 ISO `87ca0359ed25bf0aa5443d9d5d8477eab3ca541538acab05adf35aab342c0c7d` built independently from source matched the guest test image. Five dumps in one boot: `KEYBOARD | TOUCHSCREEN`, zero `STYLUS_HOVER`. [Power menu: v2 left, v3 right](mac-device/issue14-guest.png) — see the lower right. System Mac cursor not captured. [Swipe to drawer](mac-device/issue14-drawer.png), [tap Gallery](mac-device/issue14-gallery.png). Both VZ helpers and hosts exited, lab lock free. Zygote started twice in both diagnostic sessions; not benchmark evidence. No owner installation or PR merge.
