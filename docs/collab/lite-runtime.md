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
