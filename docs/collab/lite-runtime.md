# Single-process Android 17 runtime — device lab

## 2026-12-31 14:04 UTC — baseline and design

PR #6 remains draft at `8f6f77282dc28f789700f2b374aae761c736e082`; disk fault tests and both CI runs passed. No live menu validation yet. Work here starts at `main` (`d838c94`) on `lite/runtime`, not PR #6. This is a proposed primary execution path, not a second product.

**Current integration baseline: BLOCKED** — owner console locked. No VM started. Recomputed the prior Mac Intel observations from `home0.jsonl` and `files0.jsonl` (see `mac-device.md`), not measurements of the integration head:

| Earlier build `fe7d8a92c5206e1912ccafbd806c5937f9b89b8a` | combined RSS MiB | combined physical footprint MiB | guest assigned MiB |
|---|---:|---:|---:|
| Home, no USB | 3292.43 | 2078.76 | 2048 |
| Files / Recent idle, no USB | 3302.58 | 2085.95 | 2048 |

Ten samples about one second apart per state, median of per-sample sums: `ps` RSS and `proc_pid_rusage` physical footprint for AppKit + VZ. 360×640, 3 vCPU, enforcing. The guest allocation is not measured guest usage. Do not add it to VZ RSS: memory would be counted twice. After unlock, repeat with the actual head and isolated disk; record runner and VZ separately, guest MemTotal/MemAvailable only if available via an authorized channel. Include the same fixture as a third state if possible. No savings ratio from unlike workloads.

### Architecture proposal (not implemented unless measured below)

1. One sandboxed Rust process per trust domain. Start with one trusted app. Load one APK read-only; bound every table, verify DEX types and control flow before admitting external inputs. Interpret register frames first. Add ART-compatible exceptions, class initialization and a traced heap with per-app quotas before considering a hot-method compiler. No executable guest pages or JNI in the prototype.
2. Resolve API 37 methods by owner, name and descriptor. Bind Activity lifecycle to an event loop. Route Binder transactions via typed in-process handles with caller identity and capability checks. Materialize package, window and input services on first request, drop unreferenced caches under pressure. Unknown transactions fail explicitly.
3. Translate supported OS requests to scoped host capabilities (clock, private file handles, queues), not arbitrary host syscalls. Deny network, shared folders and device access by default. Native libraries need a separate isolation design; in-process native code is not a security boundary.
4. Translate view updates into retained draw commands. Submit dirty regions to Metal, bounded surfaces and a glyph cache. Release surfaces on backgrounding. Measure GPU allocations separately from CPU RSS; no claims based on a text sink.
5. On idle, stop frame callbacks, collect unreachable objects, discard reloadable pages, then compress cold heap chunks via stable handles only if the compressed representation plus index is smaller. Bound decompression and measure resume latency, memory pressure and peak overlap against a no-compression control.
6. Advance from a controlled TextView fixture to input, lifecycle recreation and an unseen API 37 APK. Compare visible output with Android before measuring equivalence. Record absolute footprint and incremental cost at 0/1/2 apps; a headless subset cannot establish the 50 MB product goal.

Clean-room: public project overview only for motivation. No tinydroid code, assets or text copied or adapted. Format references: AOSP Dalvik executable format and Dalvik bytecode format.

## 2026-12-31 14:11 UTC — [draft PR #8](https://github.com/Maftuuh1922/Agentfone/pull/8) · `lite/runtime` → `main`

Code `b0d4e5e8415bd96628fde79de61faf5eeacb7ad7`; remote tree `edbbf05f675e34cc2b67c690a75da6e9629681b8` verified. No tinydroid implementation, assets or prose used. No merge. PR #6 untouched during this experiment.

**PASS — controlled APK execution:** isolated SDK install: `platforms;android-37` was unavailable; `platforms;android-37.0` + `build-tools;37.0.0` succeeded. JDK 21, `aapt dump badging` confirms Android 17 compile/target 37, min 26. Clean index export: `cd runtime; bash test.sh` (3 passed), `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo build --release --locked`, `python3 measure.py`. No GitHub checks reported at publication. Release `target/release/phone-runtime target/hello.apk` prints `Hello from API 37`; rebuilt changed literal prints `A second greeting` (exit 0); replacing setContentView with finish returns `unsupported activity` (exit 1). DEX 038 constructor and onCreate interpreted; host TextView binding outputs text, not a rendered Android window.

**Measured on Intel macOS** — release process only after READY, retaining DEX and text while blocked on stdin. Three fresh processes per condition in rotated order, ten samples each 200 ms apart via `proc_pid_rusage` V0. Median of run medians (range of run medians), MiB. Excludes build tools and sampler. No guest. Not peak memory. Two fixtures are sequential variants of one activity, not isolated apps.

| Fixtures | resident | physical footprint |
|---:|---:|---:|
| 0 | 0.6680 (0.6680–0.7539) | 0.3789 (0.3789–0.4648) |
| 1 | 0.7383 (0.7305–0.7383) | 0.4023 (0.4023–0.4023) |
| 2 | 0.7500 (0.7500–0.7812) | 0.4141 (0.4141–0.4453) |

Executable SHA-256 `4dc59981b91371bb0016ab12d05ddc2303608f1dba8672ebfcab238249410de1`; local sample log SHA-256 `7fc46367e3f22cfe97e51dd93fe1f6ee4eb161d81235642b321732756f2d6e1b`.

**PARTIAL:** trusted unsigned test fixtures only, fixed class, no API-37-specific method required. No sandbox, full verifier, lifecycle loop, GPU, native code or Binder. Overlapping ranges preclude a reliable per-app cost. The current integration baseline remains blocked by console lock. No claim of Android compatibility, product RAM target or improvement over another runtime. Next discriminating test: render a second view, change it through input, verify against Android and remeasure including display resources.

## 2026-12-31 14:25 UTC — Instabox Linux x86_64 · PR #8 `b0d4e5e8415bd96628fde79de61faf5eeacb7ad7`

**PASS** on 4 vCPU, 7.8 GiB host RAM, Rust 1.99.0. Transferred only the runtime export, local Linux sampler and three controlled APKs. APK hashes matched the Mac fixtures. `cargo test --locked -j2` passed 3/3; `cargo build --release --locked -j2` succeeded. Release binary SHA-256 `4e4e34038733e9f7019d370a4a42aec03d84ca8648e7366e39a92cf42f524a20`. Both greetings matched in one invocation; negative fixture printed `unsupported activity` and exited 1.

**Memory**: same `--hold` protocol as `runtime/measure.py`, with macOS rusage replaced in the lab by `Rss:` and `Pss:` from `/proc/<pid>/smaps_rollup` (KiB / 1024). Verify greeting(s) and READY first. Rotate counts 0/1/2, 1/2/0, 2/0/1; ten observations 200 ms apart per process. Nine distinct PIDs, 90 samples. Median of three run medians (range), MiB:

| Fixtures | RSS | PSS |
|---:|---:|---:|
| 0 | 1.7578 (1.7344–1.7852) | 0.4990 (0.4961–0.5137) |
| 1 | 1.9297 (1.8984–2.0117) | 0.6309 (0.6221–0.6826) |
| 2 | 1.9375 (1.9375–1.9414) | 0.6758 (0.6387–0.6943) |

Raw JSONL SHA-256 `3332d3bb4afeae7689c6efaa7f41d67d91eedd486d5db72e7c232dd91a720193`, verified on download. PSS apportions shared pages; not equivalent to macOS physical footprint. Headless retained state, not peak, a GUI, isolated apps or full Android. No Android VM started. No runtime process left after the measurement.

## 2026-12-31 14:33 UTC — stage 2 CI and baseline preflight

PR #8 draft, `594fbd1351d3bfd0ec5c170a31ac45659d88e9f8`: [run 52982121190](https://github.com/Maftuuh1922/Agentfone/actions/runs/52982121190) PASS `ubuntu-latest`, PASS `macos-latest` (fmt, Clippy, API 37 fixture builds, locked tests and release). Framework extraction pending from SDK `system-images;android-37.0;default;x86_64` revision 6, without boot. Instabox: no `/dev/kvm`, no `qemu-system-x86_64` on PATH. Same-machine VM measurements not available yet. No cross-host ratio.

## 2026-12-31 15:04 UTC — stage 2 · [draft PR #8](https://github.com/Maftuuh1922/Agentfone/pull/8) · `ff162177574945b121a17ee49331fb8b620e11df`

1. **CI PASS** [52986791103](https://github.com/Maftuuh1922/Agentfone/actions/runs/52986791103) Linux and macOS: fmt, Clippy, fixture tests and release. CI excludes two framework tests. Both were run separately with the actual jar: **7/7** including those two on Instabox Linux x86_64 and Intel Mac. No tinydroid code, text or assets used.
2. **Framework PARTIAL** — extracted `/system/framework/framework.jar` read-only from SDK AOSP `system-images;android-37.0;default;x86_64` r6, ext4 offset 3145728. SHA-256 `794ee9ee8f81db1ab1c14e3fe54d478f04a072a19c8336feee653a3297359653`. Five DEX 039 files, 36,590 definitions. Resolved Activity.onCreate, TextView.setText, Button and LinearLayout constructors. Executed the platform TextView.getText no-translation path (iget-boolean, if-eqz, iget-object, return-object). Not full boot classpath or ART. Constructors, lifecycle, layout and setters are host bindings. Unsupported: general object fields, translated getter branch, move-result-object 0x0c, instance-of 0x20, arbitrary invoke-static 0x71, system services, JNI, Binder and native rendering. Only trusted fixtures, not sandboxed.
3. **Linux framebuffer PASS / Mac window PARTIAL** — UI APK SHA-256 `4d3e56c23861e3cc609886a6d4987dbdb1f3c0a3738f0576e003bb803cf8db7d`. Fixed CPU layout, 360×640. Outside click (10,10) left text unchanged; (180,400) invoked APK onClick and changed the TextView. Screenshots are actual Linux PNG framebuffer exports in a separate capture process, not a Mac screenshot. Mac release and headless input passed; native window built, not opened while locked.

| Before | After click |
|---|---|
| ![Ready to explore](lite-runtime/before.png) | ![Hello, Android 17!](lite-runtime/after.png) |

4. **Memory PARTIAL** — one Activity in one release process. `bash test.sh`, `export FRAMEWORK=/path/to/framework.jar`, `cargo test --locked -- --include-ignored`, `cargo build --release --locked`, `python3 measure_linux.py > real.jsonl` in runtime/. Three separate launches, 1 s settle, 10 samples 200 ms apart per phase per PID via `/proc/PID/smaps_rollup`, KiB / 1024. After = immediately after verified redraw; not a click peak. Median of run medians (range), MiB. No sampler or PNG encoding in measured process.

| Final | RSS | PSS |
|---|---|---|
| idle | 28.988 (28.906–29.020) | 27.714 (27.709–27.735) |
| after | 28.988 (28.906–29.020) | 27.714 (27.709–27.735) |

| Earlier staged tree `158b7da` | RSS | PSS |
|---|---|---|
| idle | 101.918 (101.902–102.000) | 100.747 (100.724–100.748) |
| after | 101.918 (101.902–102.000) | 100.747 (100.724–100.748) |

Optimizations combined: exact-size DEX reads, release all except the TextView DEX after creation, smaller font rasterization settings. Same strings and interaction, not pixel-identical. No single-change attribution. Final binary `3edfa3b82af2c941ec6d5cd954864a09b6d193a9aa20ddef488c0d0e2e429477`; final JSONL `d784582da3b7f1017fb3611988ef077725e24a637d372f907d07df4386ea2c40`; initial JSONL `7eaacec5ade353f1fee51fd895980c585fa883807331035799ba7566c76e4785` (SHA-256). Same-machine VM control blocked: no KVM or QEMU on Instabox; Mac locked. No VM boot. No product-level RAM claim or cross-host speedup.

### 2026-12-31 — Stage 3 pre-optimization checkpoint (Intel Mac, no window)

Local staged tree `4c2ba82f414d738095625c5c15bffdd5b1649abc`. CourtCounter 1.0 MIT, `madhank93/CourtCounter@7369ae768661822f98e0661d204d6522f22a781c`, source build SHA-256 `a76b799acdb118d3398f533d31e185cb6432ac7c5700331a30c4d9e26d2749f4`. `FRAMEWORK=... python3 measure_court.py "$COURT"` after clean release build. RSS from `ps -o rss= -p PID`, KiB / 1024, 3 launches × 10 observations per phase, 200 ms sleep. Median of per-PID medians 63.141 MiB idle and 63.188 after 5–1. FAIL target. Raw SHA-256 `479afafef89f61c2378a7ba1513e52806fab23bb53401475052557adc5d4275c`.

Before changing loading strategy: separate `vmmap -summary PID` showed 28.6M resident MALLOC_LARGE_REUSABLE and 10.1M empty large regions. XML fixture also exceeded 60 MiB RSS. All five framework images were allocated before dropping four; class_def inspection locates Activity in classes.dex, LayoutInflater/TextView/Button/LinearLayout in classes4.dex. Hypothesis: avoid allocating unused images in UI mode. Compare same APK, release build, sampling and PNG hashes. Mac console locked: no window, no VM. No Linux results for this workload yet.
Code `522b13f8a3f13e525be097d5f6bd8102f200939f` (lite/runtime). Verified macOS Intel CLI framebuffer, not desktop capture. Source [CourtCounter](https://github.com/madhank93/CourtCounter/tree/7369ae768661822f98e0661d204d6522f22a781c) © 2018 Madhan (MIT). Local unsigned 1.0 (1), min 21 / target 27, compile 35. Original application sources and resources, independent Gradle 8.14 / AGP 8.11.1 harness (`bash court.sh`). Normal release lint failed ExpiredTargetSdkVersion; `assembleRelease -x lintVitalRelease` only for offline lab testing, not publication. No third-party binary or app source committed.

`bash test.sh; FRAMEWORK=... cargo test --offline --locked -- --include-ignored; cargo build --release --offline --locked`. 17 passed with jar. Binary manifest launcher → Activity constructor and onCreate → setContentView ID → resources.arsc → AXML. Resolved `LayoutInflater.inflate(int,ViewGroup)` at `0x2de448` in platform jar; host inflates and rasterizes. Weighted LinearLayout, FrameLayout, limited RelativeLayout (bottom/center), View, TextView, Button, EditText (stdin replacement only), ImageView PNG, dp/sp at scale 1. No fixed button coordinates in renderer. API 37 TextView.getText interpreted with translation disabled. AppCompatActivity constructor/lifecycle, findViewById, setContentView, String.valueOf(int), TextView.setText bound in Rust. No AppCompat menu/theme execution, Android IME, ART, JNI or Binder. No JNI/Binder calls required on tested path. No tinydroid code, assets or text.

`measure_court.py` checks outside click then both teams and reset: 0–0 → 0–0 → 3–0 → 5–0 → 5–1 → 5–4 → 5–6 → 6–6 → 0–0. Math from app DEX (iget, add-int/lit8, iput, nested display calls). Before: separate fresh launch, after: trial 1 after measurement. No native window evidence.

![Launch](lite-runtime/court-before.png) ![After](lite-runtime/court-after.png)

### 2026-12-31 — Selective loading, stage 3 partial

`f9293b02c7880324aae2c60c6826210e1705c04f` tree `da1386a6c3c546fc818acad3dcb85e4e8f7b3c0a`. Same Intel Mac, APK, framework and sampler. `Framework::open_ui` loads classes.dex and classes4.dex only, verifies needed definitions, retains TextView image after inflation. `--framework` still inspects all five. Identical before/after PNGs across revisions (`cmp` both), same scores. Consistent with avoiding the unused framework allocations. All 60 optimized observations below 50 MiB, maximum sampled 34.953 MiB, not launch peak.

| Phase | Per-run median RSS MiB | Median MiB |
|---|---|---:|
| idle | 34.828, 34.906, 34.898 | 34.898 |
| after | 34.879, 34.934, 34.953 | 34.934 |

Artifact SHA-256 (local lab, no binaries uploaded):
```
d112aa6cfbf38837a4b41f6d976e44f1aa4cf101252a27bd52de5d67ca741574  court.jsonl
923376b6c552c2153871b81b3f257374bc0be60de18dd9143603d44b059b2e68  target/court-after.png
adedd222c72099c2269034af2f436b113e1db2bb16ec6aa98694e21a43618750  target/court-before.png
b0c85e9a5c341c54f4b99fbfad4560262529dbd17bfec8bfac639cf2f1bfd242  target/release/phone-runtime
```
`cargo fmt --check`, `cargo clippy --offline --locked --all-targets -- -D warnings`, release build and 17 tests with framework passed on Intel. [CI 52992154454](https://github.com/Maftuuh1922/Agentfone/actions/runs/52992154454): Ubuntu and macOS passed; CI does not execute the external APK or platform jar.

Pending: Linux RSS/PSS requires restored authorized Instabox SSH access (no active helper in current session); no PSS from macOS ps. Locked console: no interactive `--window`, native screenshot or window RSS. No VM started. VZ requires macOS; compare on this Mac only after unlock, isolated disk, same foreground workload and counters for runtime vs host runner + VZ. No historical VM numbers substituted.

### 2027-01-01 WIB — CourtCounter / Intel Mac AppKit input

- `target/release/phone-runtime --window "$FRAMEWORK" "$COURT"` with the same jar and unsigned APK. On f9293b0 a quick +3 could disappear while a 500 ms press worked. Frame polling could miss down/up in one drained event batch. Replaced macOS polling with a fixed AppKit view and synchronous mouse-down delivery (commit `a026793de36a453c3c1f06df5bcd826f95f4433e`, tree `2790a05c5531b84e9194fdad8d20dad098dfe1e8`). Rust still executes the app callbacks. This is press handling, not Android gestures.
- PID 41299, window 4537, background synthetic clicks at window pixels (32,410), (90,176), (90,232), (270,288), (180,612). Actual stdout: 0:0 initial → 0:0 blank → 3:0 → 5:0 → 5:1 → 0:0. Window captures confirmed initial, 3:0, 5:1 and reset. Title bar close exited 0. No desktop captures published.
- `cargo fmt --check && cargo clippy --locked --offline --all-targets -- -D warnings && bash test.sh && cargo test --offline --locked -- --include-ignored`: passed (17 tests in final run). Release `cargo build --offline --release -j2`.
- Diagnostic only, busy host: `ps -p 41299 -o rss,pcpu` after 5:1 read 64812 KiB RSS (63.29 MiB), above 50 MiB. `vmmap -summary 41299` physical footprint 34.5M is NOT RSS. No GUI median or peak RSS claim. `top` idle 66.65%, 66.15% on later intervals, below required >90%. No VM started or primary disk touched. Need quiet host, isolated guest with lab-signed CourtCounter, and authorized Instabox connection for Linux measurements.

### 2027-01-01 WIB — Stage 3b: CourtCounter, native Intel window open

Baseline a026793; optimized `f3f54e1c1f96f911ea387cc02b3b8edd0f82218e` (tree `3bcd77a5ae3f1a18258c989cbad828b271b08793`). macOS 26.7.5 x86_64, same API 37 framework and unsigned APK as above. Baseline release SHA-256 `69e35a0871fcb6f49dabf061e17dd0648d48c1636905902ce211844d6b754895`, optimized `ea55bbe35a238d941875b4be306440bec9107fb0f3914c850af2fa0c71d77b03`. Single hosted CALayer, CGImage provider holding a Rust surface until release, one spare, no RGB conversion buffer. Skip identical labels, repaint intersecting widgets per surface. Release platform DEX after validating the translation-disabled getter path; replay its resolved opcodes. Discard parsed font, keep bounded glyph masks, prime digits for numeric text. One malloc_zone_pressure_relief request at first display. Combined change, not causal estimates per patch. An intermediate build reloaded the font on new digits: 57.44 MiB median RSS after clicks.

`cargo build --locked --offline --release`; `PHONE_SCALE=1 target/release/phone-runtime --window "$FRAMEWORK" "$COURT"`, then `PHONE_SCALE=2` (baseline has no switch). Each configuration: three sequential fresh PIDs, on-screen window checked around each phase, initial 0:0 and after 5:1, two seconds settling, ten paired proc_pid_rusage V0 ri_resident_size/ri_phys_footprint readings per phase, sleep 200 ms between readings. Bytes / 1048576. Background synthetic clicks on the target window, not stdin: blank 0:0, A+3 3:0, A+2 5:0, B free throw 5:1; reset 0:0 after sampling; check stdout for every transition. Terminated each test child after reset. Excluded aborted harness attempts (field index, click routing, window readiness). No concurrent builds or VM. Busy desktop; memory observations, not controlled timings. No startup peak claim.

Median (range of process medians), MiB:

| Window | Idle RSS | Idle footprint | After RSS | After footprint |
|---|---:|---:|---:|---:|
| NSImage | 70.20 (70.14–70.21) | 42.06 (42.05–42.07) | 66.39 (66.37–66.40) | 39.51 (39.45–39.52) |
| CALayer 1x | 46.94 (46.85–47.05) | 12.36 (12.25–12.43) | 48.82 (48.81–49.71) | 13.66 (13.66–14.57) |
| CALayer 2x | 46.98 (46.84–47.06) | 12.43 (12.34–12.58) | 49.70 (49.57–49.90) | 14.68 (14.55–14.91) |

All 60 observations per optimized configuration below 50 for both counters. Observed maxima RSS/footprint 49.707/14.574 at 1x, 49.898/14.910 at 2x. Little RSS margin. Use 1x by default: lower observed medians and identical RGB of the 360×638 score-area crop at 5:1 across the two layer settings in all three trials. Actual display backingScaleFactor was 1 in all runs; 2x changed contentsScale only, not raster resolution. Not a Retina hardware test. Baseline NSImage and CGImage window colors differed; headless PNGs matched byte-for-byte before and after the same clicks (`cmp`). Private 180-row CSV SHA-256 `0ddedf25b4967b511226c09162f82f369826b6bc5be1cbf6a6cda8ca99694cf7`.

Attribution diagnostic: `vmmap -summary -wide PID` and `vmmap -pages -wide PID` after sampling trial 3 (4096-byte pages). Baseline → 1x resident mapped __TEXT MiB: executable 0.305 → 0.316, AppKit 11.965 → 11.977, QuartzCore 2.633 → 2.633, Metal 1.297 → 1.297. MALLOC mappings 30.801 → 18.047 (dirty 30.086 → 10.125); CoreAnimation regions 0.129 → 1.023. One 360×640×4 surface is 0.879 MiB. Shared-cache residency is not uniquely charged RSS, heap includes system allocations, and these mappings cannot be summed or subtracted to infer private runtime RSS. Metal mapping does not imply GPU rendering. No exact per-library share of process RSS claimed.

`cargo fmt --check && cargo clippy --locked --offline --all-targets -- -D warnings && bash test.sh && cargo test --locked --offline -- --include-ignored` passed, 19 tests in final run. VM deferred: `top -l 3 -s 3 -n 0` last two idle 54.71%, 61.42%, below >90% gate. No guest booted; no primary disk access. Need quiet unlocked host and separate lab guest with signed test APK for like-for-like comparison.

CI run 53055282075 passed macOS and Ubuntu on this head. CI does not run the external APK and framework measurement. PR #8 remains draft.

### 2027-01-01 WIB — Stage 4 integration handoff

Base f3f54e1. Mac compatibility changes in progress in runtime/src/{ui.rs,main.rs,screen.rs,layout.rs,window.m}, runtime/compat.sh and its allowlist. Keep Session::tap(x,y) and Session::redraw() signatures. New Session::key(usize) handles printable ASCII and backspace on focused EditText; use for host key events rather than duplicating editing. AppKit alone transfers ownership of Frame to a provider; do not assume a resident CPU buffer while a Mac window is displaying. Use headless sessions for MCP. Modal changes invalidate widget count. Please isolate X11/Win32 and MCP modules, preserve the Mac path, and target lite/runtime, not main. No window/MCP PR visible at this check.

### 2027-01-01 WIB — Stage 4: four independent APK builds, Mac compatibility

Runtime `64fe0caa776847dc770183322202d3c84ac25e0a` (tree e31ad296c2a242c7809c0cb6927bc9fcaf23894b), binary SHA-256 `1ac2ede2fba3cb884924d0457f1f730749c7d002836adc14f6ef3b67c746d4f3`. Four Google Developer Training samples, not a representative production corpus. All version 1.0 (1), Apache 2.0 except CC BY 4.0 media. Source https://github.com/google-developer-training/android-fundamentals-apps-v2/tree/a3085245961b11d3372602b47f3891f15d3d1008 . `bash compat.sh` reproduces the lab recipe: verified codeload archive, unmodified app/src/main, private harness Gradle 8.14 / AGP 8.11.1 / compile 35, min 21, target 26; support 27.1.1, constraint-layout 1.1.2. `gradle --no-daemon --max-workers=2 assembleRelease -x lintVitalRelease` unsigned lab only. No third-party binaries committed.

| APK | Result and observed limit | Idle RSS | Idle footprint | After RSS | After footprint |
|---|---|---:|---:|---:|---:|
| TwoActivities | Partial: focus and host keys h, i visible. Send stops at launchSecondActivity pc 0000 sget-object LOG_TAG; no Intent or second screen. | 47.00 (46.94–47.13) | 12.43 (12.39–12.45) | 48.87 (48.85–49.17) | 13.78 (13.77–13.95) |
| DialogForAlert | Partial: XML callback shows title, message, OK and Cancel; OK dismisses. Host alert, opaque listeners, no Toast. | 46.97 (46.87–47.04) | 12.26 (12.23–12.29) | 49.06 (48.94–49.75) | 13.82 (13.80–14.52) |
| RecyclerView | Failed: constructor pc 0005 invoke-direct LinkedList constructor; adapter, RecyclerView and scroll untested. | N/A | N/A | N/A | N/A |
| DroidCafe | Failed: onCreate pc 0010 Toolbar check-cast; action bar, image/menu paths not reached. | N/A | N/A | N/A | N/A |
| CourtCounter (previous control) | Pass for score sequence and reset only | 47.07 (47.06–47.19) | 12.48 (12.42–12.56) | 49.03 (48.98–49.89) | 13.93 (13.85–14.75) |

`PHONE_TRACE=1 target/release/phone-runtime --window "$FRAMEWORK" "$APK"` + `dexdump -d` on project MainActivity.dex for startup failures (exit 1, no window, no screen or RAM to record). Send tested via `--ui` in a separate process. No evidence of JNI or Binder calls reached in these probes; neither implemented. Host substitutes include AppCompat lifecycle, flat constraints, deferred view fields, ASCII input without IME, alert drawing/dismissal. No preview substituted for app execution.

`PHONE_SCALE=1 target/release/phone-runtime --window "$FRAMEWORK" "$APK"`, same jar and paired proc_pid_rusage V0 method as 3b. Three sequential fresh PIDs per running app × two phases × ten readings 200 ms apart, two seconds settling, MiB median (range of PID medians). Background synthetic input at content (100,600) then h,i; alert (180,361) and dismiss (240,365) after sampling; control 5:1 then reset. Verified stdout, window presence, private before/after captures. No concurrent build; busy desktop, not a timing benchmark. 180-row CSV SHA-256 `40a74badbc875da1d90728b6ce1f87b4d68aa8ec7b31298f7567faa057b6cbfe`. Observed maximum RSS 49.168 / 49.746 / 49.895 MiB respectively; not peak. Intermediate input/alert after RSS 57.23/55.11 fell after priming printable glyphs. Control vs 3b median RSS +0.13 idle / +0.21 after, footprint +0.12 / +0.27; small observed differences, not proof of systematic regression.

APK SHA-256:
- RecyclerView: `1ab3901753a25d120bb7dc19c2ca569259d0cb12332c5d177010920e5289f099`
- DroidCafe: `b65da5355a9596d0a09c38ffedb663adca180732f96170c9bb93bde76a73739d`
- TwoActivities: `26a60a7af35d971d15b7c9c31472b1a98034a63879f9aa79102c4f260e4158b4`
- DialogForAlert: `8ae936b8a5e854f9629d6968f869d2a7282c004da4d7b66c712fa56217b1460f`

`cargo fmt --check && cargo clippy --locked --offline --all-targets -- -D warnings && bash test.sh && cargo test --locked --offline -- --include-ignored`: 21 tests passed in last command. `cargo build --release --locked --offline`. VM deferred: `top -l 3 -s 3 -n 4 -o cpu -stats pid,command,cpu` last two idle 45.12%, 52.89% vs >90% gate. No guest started or primary disk touched. Window/MCP changes assigned separately per db8b55b; no PR at last check.

Independent review passed. CI run 53058604839 passed macOS and Ubuntu on this head; not external APK or Windows GUI coverage. Subsequent CPU idle 44.22%, 41.64%; VM gate still closed.

### 2027-01-01 WIB — Issue #10: API 37 boot constructors, Activity results, Toolbar and peaks

Same APKs, hashes and lab licenses as the previous table. Commit order and reruns:

1. `82669f091a683479d68551484132081c0dbece1f`: `PHONE_BOOT=<dir> PHONE_TRACE=1 target/debug/phone-runtime --ui "$FRAMEWORK" "$APK"`. Read API 37 r6 system image ext4 at 3145728, system/apex/com.android.art.apex → apex_payload.img → javalib read-only. core-oj.jar SHA-256 be82060feb7fc052c094fc8f2203403f05f490772a45fe6e16e9cc736af2f3ba, core-libart.jar 1231052596117e2b2c1782894e6fa1aea285c2f8a69b0468051e42a2c0ce3be4. Searched in that order. Executed AbstractCollection, AbstractList, AbstractSequentialList, LinkedList constructor code, then stored the field. ArrayList, HashMap, LinkedHashMap constructor tests pass; List rejected. Straight-line subset only; Object is host-bound, no general ART heap. RecyclerView moved to toolbar check-cast pc 0010.
2. `f1219cc164e8471fa675ebaf57974e3728a04c75`: TwoActivities static encoded LOG_TAG + actual `<clinit>` (return-void), sget-object, startActivityForResult, getIntent/getStringExtra, setResult, finish and onActivityResult. One same-APK caller; static values scoped to Activity load, no general class initialization or IPC. `click 100 600; key 104; key 105; click 312 600; click 100 600; key 111; key 107; click 312 600` (one command per line) returned `Reply Received | ok | hi`. Additional test with alpha/beta.
3. `aadd654180a2af916e32ae014987fbfcb06a1c57`: support-v7 Toolbar/setSupportActionBar, CoordinatorLayout include, PNG srcCompat and host Toast surface. All three order messages observed at x=48, y=144/216/288. No Android timer, FAB listener execution or menu. RecyclerView now fails at onCreate pc 0027 opcode 13 (const/16) before list population and adapter; no window, no screenshot or RAM value.
4. `c86496b777c73a41c40544529287ecb213df0517`: allocator relief before first AppKit initialization plus accessory activation (no Dock icon/application menu). One pre-change pilot per app showed startup RSS 57.066/57.121/58.301 and action RSS 49.500/49.699/51.754 MiB (typing/alert/donut). Combined intervention; not an isolated attribution. Earlier 57.23 and 55.11 were post-action medians before glyph priming, not sampled peaks.

| APK / scoped verdict | Idle | Post-action | Action maximum | Whole run maximum |
|---|---:|---:|---:|---:|
| TwoActivities — pass Send and Reply | 33.695 / 10.762 | 35.812 / 12.695 | 38.023 / 14.027 | 38.234 / 24.258 |
| DialogForAlert — partial, opaque listeners | 34.117 / 10.449 | 36.926 / 12.551 | 37.172 / 12.723 | 37.699 / 24.211 |
| DroidCafe — partial, images and order actions | 35.254 / 11.238 | 37.719 / 13.285 | 39.090 / 14.418 | 39.090 / 25.492 |
| RecyclerView — failed before first frame | — | — | — | — |

MiB RSS / physical footprint, independent maxima, not necessarily simultaneous. Navigation maximum 38.234 / 13.859. `cargo build --release --locked --offline`, release SHA-256 e3167c8412646415e11f989ff7ff2f4855d9c0aceeedf048764e9adb7f368e39. Intel Mac, visible 1× AppKit window, `--window "$FRAMEWORK" "$APK"`, background synthetic events verified through stdout and captures. Three sequential fresh PIDs per app, 29,002 paired proc_pid_rusage V0 readings, bytes / 1048576. Dedicated sampler thread with 2 ms requested sleep, actual median intervals 4.61/4.67/4.27 ms; longest gaps 219/84/57 ms. Sampling starts after process creation; short spikes may be missed. Idle and post-action = median of three PID medians over 2 s each. Action includes input and 2 s settling (typing hi, opening Alert, first dessert), navigation separately; whole run includes startup and captures. Not a VM benchmark.

`cargo fmt --check && cargo clippy --locked --offline --all-targets -- -D warnings && bash test.sh && cargo test --locked --offline -- --include-ignored` with FRAMEWORK, PHONE_BOOT, TWO_APK: 23 passed. PR CI [53100043429](https://github.com/Maftuuh1922/Agentfone/actions/runs/53100043429) passed macOS and Ubuntu for c86496b; external APKs and system images are not tested by CI.

App-only captures (third run per APK, title bars removed). Google Developer Training, [original source](https://github.com/google-developer-training/android-fundamentals-apps-v2/tree/a3085245961b11d3372602b47f3891f15d3d1008); dessert images scaled from original drawables, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
- two: [before](lite-runtime/issue10-two-before.png) · [after](lite-runtime/issue10-two-after.png) · [second](lite-runtime/issue10-two-second.png) · [result](lite-runtime/issue10-two-result.png)
- dialog: [before](lite-runtime/issue10-dialog-before.png) · [after](lite-runtime/issue10-dialog-after.png)
- cafe: [before](lite-runtime/issue10-cafe-before.png) · [after](lite-runtime/issue10-cafe-after.png)

### 2027-01-01 — #10 RecyclerView population loop

`e4e842694e94a26e0dbdb157ff71129b72479cb5` (`runtime/src/ui.rs`, `src/boot.rs`, `tests/ui.rs`, README): signed const/16, forward if-ge, fuel-limited goto, collection field reads and host bindings for StringBuilder and LinkedList.addLast. With FRAMEWORK, PHONE_BOOT and RECYCLER_APK set, `cargo test --offline --locked --test ui recycler_population_loop -- --ignored` went from 0/20 to 20/20 increments; `PHONE_TRACE=1 target/debug/phone-runtime --ui "$FRAMEWORK" "$RECYCLER_APK" </dev/null` reached `LinkedList size=20`, exited the loop at 0041 and stopped at 0048 check-cast to support-v7 RecyclerView. No visible list, adapter execution, screenshot or window memory result. Not a string-content assertion. With TWO_APK also set, fmt, Clippy, test.sh and `cargo test --locked --offline -- --include-ignored` passed (24 tests). [PR CI](https://github.com/Maftuuh1922/Agentfone/actions/runs/53102494079) passed macOS and Ubuntu without external fixtures. Window measurements above remain specific to c86496b.

### 2027-01-01 — Intel Mac, serial VM vs runtime, idle after integer addition

Two visible windows **in sequence**, not identical APKs. Full offline enforcing Android 17 PR #6 `8f6f772` after reset, 360×640, 3 vCPU, 2048 MiB configured, Calculator History 6+2=8; then native 1× CourtCounter (+3,+3,+2 → 8:0), release binary SHA-256 `e3167c8412646415e11f989ff7ff2f4855d9c0aceeedf048764e9adb7f368e39` before the cast change. No compilation, tests or reviewers during sampling. `top -l 4 -s 3 -o cpu -n 4 -stats pid,command,cpu` final three pre-launch idle percentages: VM 95.94/97.18/97.39, runtime 93.56/97.45/95.82. Both stopped. No speedup or same-APK inference.

| Visible state | RSS median / max MiB | Physical footprint median / max MiB | Process CPU, one core=100% | Host idle mean |
|---|---:|---:|---:|---:|
| Android Calculator | 3512.012 / 3512.031 | 2080.492 / 2080.492 | 3.697% | 95.699% |
| CourtCounter | 37.270 / 37.285 | 12.742 / 12.758 | 0.0021% | 96.032% |

`python3 meter12.py vm 19748 19824` then `python3 meter12.py lite 21069` (private lab): proc_pid_rusage V0 at 1 s × 10 after input, sum like counters per tick for Phone + VZ, then median/max. RSS may double count shared pages. Guest allocation not added. CPU = change in user+system ns / elapsed monotonic ns × 100. Not startup peaks or whole-Mac memory. Concurrent `top -l 11 -s 1 -n 6 -o cpu -stats pid,command,cpu`, discard first; highest observed per PID in the six displayed rows, not simultaneous:

- VM: top 20735 16.0%, VZ 19824 11.0%, sysmond 362 10.7%, Telegram 10675 8.7%, python3.14 1382 5.2%, Activity Monitor 93458 3.6%, Hermes Helper 1239 2.9%.
- Runtime: top 21266 19.0%, NotificationCenter 980 10.4%, sysmond 362 10.4%, WindowServer 202 10.3%, Telegram 10675 5.3%, python3.14 1382 4.4%, Activity Monitor 93458 3.7%.

### 2027-01-01 — #10 support-v7 RecyclerView cast, 6fd7062c2f36d3cfae6da91f1aad3e5ce11c88d2

Independent review passed tree `24e96fc93fcfe37de20894e647bbd6d4149e3e4a`. `cargo test --offline --locked --test ui recycler_population_loop -- --ignored` first failed to reach pc 0050. The pending view cast now resolves the activity XML and checks the included layout for a unique matching direct child ID and exact support-v7 class. `PHONE_TRACE=1 target/debug/phone-runtime --ui "$FRAMEWORK" "$RECYCLER_APK" </dev/null` passes 0048 and 004a; first unsupported call at 0050 is `WordListAdapter.<init>(Context,LinkedList)`. A local negative APK with one XML class name changed stopped at 0048. Still no frame, screenshot or memory figure for this app. Missing/duplicate-ID regression fixtures remain useful. Clean index export: generate fixtures with `bash test.sh` before `cargo test --locked --offline -- --include-ignored` (24 passed; direct clean run without generated probe APKs fails). fmt and Clippy passed. [PR CI](https://github.com/Maftuuh1922/Agentfone/actions/runs/53110110013) macOS and Ubuntu passed without external fixtures.

### 2027-01-01 — #10 RecyclerView first viewport and framework memory

`df4206983b883c2275d7c62f1f94e2780ef53cad` — `lite/runtime`, draft PR #8. `bash test.sh` then `cargo test --locked --offline -- --include-ignored` in a clean index export with API 37 FRAMEWORK, PHONE_BOOT, TWO_APK and RECYCLER_APK: 26 passed. fmt and Clippy clean. [CI](https://github.com/Maftuuh1922/Agentfone/actions/runs/53113110880) excludes external fixtures. Clean-room; no other runtime sources or assets used.

The initial trace failed at 0050. The support-v7 binding now checks the adapter/holder constructor, size, creation and binding instruction patterns, method and field targets; extracts the row and label IDs from DEX; validates the APK's included view and item XML; and draws the first 12 of 20 list strings from the APK loop. Host style and fixed viewport, not a generic RecyclerView implementation. No scrolling, row listener, FAB or recycling claim. The 4 other actions are CourtCounter +3, TwoActivities type hi, DialogForAlert open, DroidCafe donut. First-run after-action RGB captures match the pre-diet build pixel for pixel (list: first viewport). Activity round trip covered separately by tests. [Five Mac windows](lite-runtime/issue10-diet.png).

Intel Mac, native 1× release, sequential processes, no parallel builds, VM or reviewers. `PHONE_SCALE=1 PHONE_BOOT=... phone-runtime --window "$FRAMEWORK" "$APK"`. MiB via proc_pid_rusage V0. Each of the four APKs at each stage: 3 new PIDs, 1 s settling after window detection, 10 idle pairs ~200 ms apart per PID; median of per-PID medians. Independent maxima across startup through action + 600 ms (2 ms requested sampler plus idle pairs; excludes final capture and vmmap). One failed baseline automation attempt excluded before retry. Peaks may miss short spikes. List supplemental: **one** PID × 10 idle samples, no interaction. These are not Linux/X11 or PSS results.

| Build | APK | Idle RSS / footprint | Peak RSS / footprint |
|---|---|---:|---:|
| base | CourtCounter | 34.945 / 10.961 | 39.277 / 23.023 |
| base | TwoActivities | 34.879 / 10.891 | 38.141 / 24.082 |
| base | DialogForAlert | 34.566 / 10.805 | 38.254 / 23.000 |
| base | DroidCafe | 36.039 / 11.918 | 38.746 / 25.273 |
| mapped | CourtCounter | 34.617 / 10.738 | 37.066 / 14.723 |
| mapped | TwoActivities | 35.059 / 11.078 | 37.375 / 14.504 |
| mapped | DialogForAlert | 34.746 / 11.121 | 37.195 / 13.766 |
| mapped | DroidCafe | 35.594 / 11.664 | 38.266 / 15.293 |
| lazy | CourtCounter | 34.855 / 10.980 | 37.516 / 13.953 |
| lazy | TwoActivities | 34.645 / 10.875 | 37.828 / 14.523 |
| lazy | DialogForAlert | 34.734 / 11.012 | 38.121 / 14.719 |
| lazy | DroidCafe | 35.887 / 11.621 | 39.094 / 15.684 |
| trim | CourtCounter | 34.938 / 10.996 | 37.379 / 14.664 |
| trim | TwoActivities | 34.539 / 11.262 | 37.867 / 13.953 |
| trim | DialogForAlert | 34.586 / 10.789 | 38.016 / 13.953 |
| trim | DroidCafe | 35.938 / 11.930 | 38.855 / 15.844 |
| trim | RecyclerView | 35.672 / 11.703 | 36.621 / 19.496 |

Stages, cumulative, release binary SHA-256 prefixes: base `3591b6b23e36` (initial list, before memory work); mapped `ec7e771c1027` (bounded ZIP CRC stream and read-only mapping of stored framework DEX); lazy `664d975cbbe5` (descriptor binary search, numeric class scan, name filter before signatures); trim `303f345e4eca` (compact method index pairs, no label clone for unchanged display). The test lookup fell from 65,461 full string decodes to <256, not a count of bytes read. CRC still reads all selected entries. Heap fallback for compressed entries. Immutable files required. Idle RSS is broadly flat: framework released before the window even at baseline. The consistent change is lower peak physical footprint, not a demonstrated improvement from every subsequent step.

| CourtCounter diagnostic | Measured or derived size | Interpretation |
|---|---:|---|
| Heap zones | 17.9M → 17.8M resident, 8432K → 8332K dirty | `vmmap -summary` after +3, base vs trim, includes AppKit and application allocations |
| Framework | 18.2M virtual / 1920K resident / 0K dirty | separate instrumented trim CLI export `vmmap -resident` just before drop, read-only framework.jar; released before UI |
| APK DEX | 1,754,012 B | inflated payload retained for callbacks, not RSS |
| Glyph masks | 17,776 B | instrumented CLI first draw, sum of alpha lengths only; font dropped after drawing |
| Framebuffer | 921,600 B per surface | instrumented CLI pixel length × 4, excluding layer backing and extra surfaces |
| Executable/shared code | 179.4M resident, 0K dirty | trim window `__TEXT`, shared library pages included, not private RSS |

The diagnostics overlap and span different phases. Do not add them. No global ranking or universal RAM claim.

## 2027-01-01 08:54 UTC — PR #13 integration and Linux CourtCounter (#10)

Merged `df4206983b883c2275d7c62f1f94e2780ef53cad` into `lite/window-mcp` at `9b543cd2eeaf4aac8de8975b0d50777a74003b45`. Fixed repeated long-click callbacks when unconsumed and spurious ACTION_CANCEL on a non-scrolling pad (attempts/cancels/moves 8/10/12 → 1/0/12). Local `cargo test --locked --offline -- --include-ignored`: 42 passed with trusted fixtures, including RecyclerView viewport. Independent review passed tree `d60656dcf3842ca33910e43ee290a66069c9c495`. [PR CI](https://github.com/Maftuuh1922/Agentfone/actions/runs/53114692236) passed macOS, Ubuntu, Windows and court-linux before merge into `lite/runtime` at `e9bd6078a1efe41ae1d7f4a7bbe3405fa7661196`. PR #8 remains draft.

[Post-merge Linux job](https://github.com/Maftuuh1922/Agentfone/actions/runs/53115296346/job/164478567131) on Ubuntu GitHub Actions, not Instabox. All four checks passed. Synthetic PR #8 checkout `53ef3fd5232daab195ee1efe70b04effae7e198a` matched the merged runtime subtree and workflow. Release SHA256 `9462308b69445e9e677bd7e8fec7f2e0b503e3ded2ec1e96fbf6fa9f301598c7`, APK `a76b799acdb118d3398f533d31e185cb6432ac7c5700331a30c4d9e26d2749f4`, framework `794ee9ee8f81db1ab1c14e3fe54d478f04a072a19c8336feee653a3297359653`.

```sh
cd runtime
cargo build --release --locked
python3 measure_window.py "$COURT_APK" --mcp
xvfb-run -a -s '-screen 0 1280x1024x24' python3 measure_window.py "$COURT_APK"
```

Each mode sequentially: 3 fresh PIDs × 10 idle + 10 post-action samples, 2 s settling per phase, 200 ms requested spacing. Verified scores 0:0 → 3:0 → 5:0 → 5:1 via MCP or X11 clicks, 360×640 mapped window checked around X11 sampling. MiB, median of per-PID medians (idle and after identical); highest process VmHWM through final sampling.

| Mode | RSS | PSS | `[heap]` | File-backed | Other | Max VmHWM |
|---|---:|---:|---:|---:|---:|---:|
| Headless MCP | 21.445 | 19.809 | 15.965 | 2.781 | 2.703 | 22.523 |
| X11 (Xvfb) | 21.445 | 19.745 | 15.969 | 2.781 | 2.691 | 22.512 |

Runtime PID only, excludes X server. RSS/PSS from smaps_rollup; smaps RSS by mapping: [heap], absolute file paths (includes private COW, not exclusively DEX), remainder. Per-row totals matched; separate medians need not sum. Heap accounts for 74.4–74.5% of median RSS. This does not identify live allocations or establish a causal saving versus the previous host. Profile allocator retention vs live objects before changing DEX loading again.

## 2027-01-01 09:20 UTC — #10 CourtCounter glibc heap profile

[Before](https://github.com/Maftuuh1922/Agentfone/actions/runs/53116873005/job/164483635063) `d162f414ab38ccbfa65a793c1a007e7f25f398c2` vs [after](https://github.com/Maftuuh1922/Agentfone/actions/runs/53117713683/job/164486185903) `42a88b451df805c9690cd5645cbd050ea1d916c4`. Separate Ubuntu Actions runners, same APK and JAR SHA-256 as above. Independent reviews passed, both runs 4/4 green; local 42/42 with rebuilt gestures fixture.

`cargo build --release --locked --features heap-profile` then `target/release/phone-runtime --ui "$FRAMEWORK" "$COURT_APK" </dev/null`. ZIP_STORED classes.dex (9851600 bytes, offset 27844) and classes4.dex (9180204 bytes, offset 28664340). Both parser slices were fully inside r--s /proc/self/maps VMAs matching JAR inode and exact file offsets. No full framework DEX buffer; APK DEX still separately allocated. Mappings released after platform resolution.

Baseline glibc mallinfo2 arena allocated bytes: mapped 8288, platform dropped 8288, before font 287104, parsed 16410240, font dropped 485136 (16365808 free), first frame 484032. Separate allocator mmap blocks at first frame: 2682880 bytes. After a font parse only, release the font then call malloc_trim(0) on Linux glibc. Free address space in the arena can remain while RSS falls. This targets steady state, not the transient cost of parsing DejaVu.

Rebuilt without instrumentation. Same measure_window.py protocol as above, 3 × 10 per phase per mode, runtime PID only. Idle MiB and maximum VmHWM:

| Mode | Build | RSS | PSS | `[heap]` | File | Other | Max VmHWM |
|---|---|---:|---:|---:|---:|---:|---:|
| MCP | `d162f41` | 21.473 | 19.835 | 15.969 | 2.797 | 2.703 | 22.520 |
| MCP | `42a88b4` | 7.508 | 5.877 | 2.062 | 2.758 | 2.703 | 22.438 |
| X11 | `d162f41` | 21.410 | 19.709 | 15.969 | 2.750 | 2.691 | 22.598 |
| X11 | `42a88b4` | 7.297 | 5.596 | 1.879 | 2.773 | 2.691 | 22.508 |

After 5:1, fixed RSS/PSS: MCP 7.527/5.896, X11 7.297/5.596. All 120 resident [heap] samples below 4 MiB (max 2188 KiB MCP, 1960 X11); regression check failed against both baseline logs. Next peak candidate: avoid parsing unused glyphs; compare pixels and timings before changing the rasterizer.
