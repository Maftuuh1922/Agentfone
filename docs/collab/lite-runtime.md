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
