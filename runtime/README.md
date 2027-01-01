# Agentfone Lite

Agentfone Lite is the single-process phone. `cargo build --release --locked` writes `target/release/agentfone` and `target/release/phone-runtime`. The lite engine stays in `phone-runtime`. The launcher, VM download, and update check live in `agentfone`, so the lite idle path does not carry that code. Open `agentfone` with no arguments to choose LITE, VM, or AUTO. `--engine lite|vm|auto` skips that screen. `agentfone install app.apk` copies a package into `~/.agentfone/apps`, and `agentfone apps` lists that folder. The lite home screen reads the same folder. Dropping an APK into that folder is enough; the home screen also has Tambah APK. If the VM image is missing, the VM card shows `PERLU UNDUH` and choosing VM asks before the download. `agentfone vm install|status|remove` does the same from the command line. `agentfone update --check|--apply` checks the latest GitHub release. The window title is `Agentfone`.

The VM image is not published yet. The signed manifest format is `runtime/vm-manifest.py`. A download checks the Ed25519 signature, resumes with HTTP Range, and stores the image under `~/.agentfone/vm/<version>/`. The image is fetched again only when that version changes. The native VM launcher still has to boot that image.

The lite window was measured on 1 January 2027 on this x86_64 machine. CourtCounter idle Rss, from `measure_window.py` under xvfb, had launch medians 7.484, 7.512 and 7.418 MiB; the median of those is 7.484 MiB, which the LITE card shows. Headless CourtCounter idle Rss on the same build had launch medians 7.684, 7.652 and 7.648 MiB; the median is 7.652 MiB. The launcher window alone, three launches, 10 `VmRSS` samples 200 ms apart after a 2 s settle, had launch medians 6728, 6812 and 6796 KiB (6.637 MiB). Before this redesign the same launcher measurement was 6.531 MiB. The lite window mapped in a median 22.8 ms over five launches; the launcher window mapped in a median 24.9 ms over three launches. The LITE card shows 23 ms. These figures are from this machine, not a private-memory budget.

Only run locally built fixtures. Not a sandbox, installer, DEX verifier, or general Android implementation. Only the reviewed CourtCounter source build below is in scope beyond our fixtures. From `runtime/`, set `ANDROID_HOME` to an SDK with `platforms;android-37.0` and `build-tools;37.0.0`, put JDK 21 and stable Cargo on PATH, and use a private writable TMPDIR. Requires zip and Python 3.

```sh
bash test.sh
cargo build --release --locked
target/release/phone-runtime target/hello.apk
python3 measure.py
```

`test.sh` builds the unsigned fixtures before Cargo integration tests. The control changes the greeting; a second control replaces setContentView with unsupported finish. `measure.py` checks stdout before sampling a waiting process retaining the DEX and output, not an active render loop. Each row contains ten macOS RUSAGE_INFO_V0 pairs [resident, physical footprint] in bytes. Two fixtures are not two independent Android apps. Do not extrapolate to product memory.

For the initial text-only probe the known entry class is fixed. The original CLI path loads stored classes.dex (038), resolves the constructor and onCreate by class data and descriptor, and interprets a straight-line subset of register instructions. Host bindings model a single TextView; setContentView produces terminal text, not pixels. The APK targets API 37 but uses no API-37-only features. No manifest dispatch, signature checks, ART, JNI, Binder, permissions, resources, input or GPU. Unsupported opcodes fail; malformed inputs are outside scope. No tinydroid code, assets or text used. Format references: [DEX](https://source.android.com/docs/core/runtime/dex-format), [instructions](https://source.android.com/docs/core/runtime/dalvik-bytecode).
## Stage 3: XML Activities on Linux and macOS

Use only your own trusted, read-only system image. Extract `/system/framework/framework.jar` from AOSP SDK `system-images;android-37.0;default;x86_64` revision 6. Do not use the SDK stubs or commit the jar. Tested SHA-256 `794ee9ee8f81db1ab1c14e3fe54d478f04a072a19c8336feee653a3297359653`. Requires stored DEX files and the matching TextView implementation. The code is not a validator for arbitrary APKs or jars.

```sh
# After bash test.sh and the release build above:
export FRAMEWORK=/absolute/path/to/framework.jar
cargo test --locked -- --include-ignored
target/release/phone-runtime --framework "$FRAMEWORK"
# Linux: DejaVuSans.ttf from fonts-dejavu-core; save requires new paths.
printf 'save a.png\nclick 180 240\nsave b.png\n' | target/release/phone-runtime --ui "$FRAMEWORK" target/ui.apk
# Linux measurement; use a fresh target without before.png or after.png
python3 measure_linux.py >samples.jsonl
# On an unlocked Mac with supplemental Arial and an interactive desktop:
target/release/phone-runtime --window "$FRAMEWORK" target/ui.apk
```

The fixed-size macOS window uses AppKit on the main thread. A single hosted CALayer displays a CGImage backed by the immutable Rust surface. A provider callback recycles at most one spare; a busy surface is never mutated. Only changed text can invalidate this fixed layout. Repaint includes overlapping widgets and falls back to the full surface for long overlap chains. Parsed fonts are temporary; numeric labels prime the ten digits and the retained glyph set is capped. macOS receives one allocator pressure-relief request at first display.

For a scale comparison, set `PHONE_SCALE=1` (default) or `PHONE_SCALE=2` before `--window`. This changes layer metadata only; the raster stays 360×640 and stderr reports the actual display scale. For each setting, launch three independent processes sequentially. Keep the window open, wait two seconds, take ten paired `proc_pid_rusage` V0 resident-size/physical-footprint samples 200 ms apart, click through 5:1 below, wait two seconds and repeat. Reset only after sampling. Use bytes / 1048576 and the median of process medians. Do not count shared library map residency as private memory.

The input loop is event driven. It dispatches each mouse-down before waiting for another event, rather than polling the button once per frame. To check short clicks on CourtCounter, click blank space (32,382), then (90,148), (90,204), (270,260), (180,584), relative to the content top-left. Expect 0:0, 3:0, 5:0, 5:1, 0:0 in both the window and stdout. Close using the title bar. This tests press handling, not Android gesture cancellation or a native keyboard.

`--ui` and `--window` share a CPU framebuffer. The manifest selects the launcher Activity. Its DEX calls setContentView(int); resources.arsc selects binary XML. The API 37 LayoutInflater.inflate(int, ViewGroup) definition is required, but measurement, inflation and drawing are Rust bindings, not execution of that method. The runtime interprets the translation-disabled platform TextView.getText branch. UI mode loads only classes.dex and classes4.dex for this pinned jar and releases both platform images once the fixed translation-off getter path is resolved. Each text read interprets the retained opcode/register words for that path, not arbitrary branches. `--framework` inspects all five. Only the `court-linux` CI job obtains the platform jar, for the window and MCP tests; run the other ignored tests locally.

Supported subset: FrameLayout, weighted LinearLayout, RelativeLayout (parent bottom/center horizontal only), View, TextView, Button, EditText (click then `edit sample` via stdin, not an IME), PNG ImageView, dp/sp at density and font scale 1. `bounds` lists painted rectangles. No theme engine, accurate text shaping, native keyboard or full resource configuration selection. This is a trusted-input probe, not an APK sandbox. Do not run downloaded binaries.

### External app lab

[CourtCounter](https://github.com/madhank93/CourtCounter/tree/7369ae768661822f98e0661d204d6522f22a781c), MIT (Madhan, 2018). Use `bash court.sh` with Gradle 8.14, JDK 21, Android SDK platform 35 and matching build tools. It verifies the source archive, uses unmodified app sources/resources and a separate AGP 8.11.1 build harness; the unsigned target-27 lab APK is not a Play release. Compare the printed hash with the lab record; timestamps/toolchains may affect APK bytes. No APK, dependency binaries or app sources are included.

```sh
# Set COURT to the printed absolute APK path. Use a fresh target for PNGs.
python3 measure_court.py "$COURT" >court.jsonl
target/release/phone-runtime --window "$FRAMEWORK" "$COURT" # unlocked Mac only
```

The interpreter executes Activity integer field access, literal arithmetic, XML callbacks and nested app display methods. Host bindings cover AppCompatActivity/Activity construction and onCreate, setContentView, findViewById, String.valueOf(int), and TextView.setText. No support library execution, menus, Binder, JNI, ART or system server. Unsupported instructions stop execution. Measurements use steady-state process RSS (macOS ps or Linux smaps_rollup), plus PSS on Linux only. They exclude the window, peak load and VM; see below for the Linux window. No tinydroid code, assets or text used.

### Windows on Linux and Windows

`--window` also opens a native window on Linux (X11, through the pure-Rust x11rb) and on Windows (Win32, through windows-sys). Both follow the Mac window: one fixed 360×640 surface at 1x, sent straight from the Rust framebuffer without a second copy in this process. Only changed rows are sent, and nothing is drawn while the app is idle. The loop blocks until the next event. Left clicks, mouse wheel, Unicode keys, Return and backspace reach the app. The code is in `src/native/`.

- Linux needs an X server with a 32-bit RGB visual and DejaVuSans.ttf. On a Wayland desktop it needs Xwayland; there is no native Wayland window.
- Windows needs Arial. The process does not declare DPI awareness, so Windows may scale the window on a high-density display.
- Touch relies on the system turning it into a left click. It has not been tested with a touch device.
- There is no IME, drag, scroll or resize.

**Interactive testing on a physical Windows machine was not done.** CI runs the automated tests on a hosted Windows runner. One of them opens a real window, reads back painted pixels and posts mouse, key and close messages.

To test CourtCounter in an X11 window with injected clicks, use a display without other windows. The test compares the window with the headless PNG after each click, and again after the window is hidden and shown:

```sh
export FRAMEWORK=/absolute/path/to/framework.jar COURT_APK="$COURT"
xvfb-run -a -s '-screen 0 1280x1024x24' cargo test --locked --test window -- --ignored
```

#### Memory with the window open on Linux

```sh
# Needs xvfb and xdotool
cargo build --release --locked
xvfb-run -a -s '-screen 0 1280x1024x24' python3 measure_window.py "$COURT" >window.jsonl
```

The script starts three fresh processes one after another. For each, it waits for the 0:0 output and a visible 360×640 window, waits two more seconds, then takes ten samples 200 ms apart of `Rss` and `Pss` in `/proc/PID/smaps_rollup`. It clicks blank space and then through 3:0, 5:0 and 5:1, checking stdout after each click, waits two seconds and samples again. The table shows the median of the three process medians, with their range. Peak is the highest `VmHWM`, which covers startup. MiB is KiB / 1024.

| CourtCounter, X11 window open | RSS | PSS |
| --- | --- | --- |
| Idle at 0:0 | 22.734 MiB (22.734–22.832) | 21.083 MiB (21.083–21.181) |
| After clicking to 5:1 | 22.734 MiB (22.734–22.832) | 21.083 MiB (21.083–21.181) |
| Peak | 22.832 MiB | |

Measured on 1 January 2027 on an x86_64 virtual machine with Ubuntu 24.04.5, Linux 6.12.120, Xvfb 21.1.12 and rustc 1.101.0. Both rows are equal because the clicks reuse memory the process already holds; a separate check counted no page faults across five clicks. The numbers cover the runtime process only. The X server keeps the window pixels in its own process, which is not counted. Linux RSS is not comparable with the macOS resident size or physical footprint. The `court-linux` CI job repeats this measurement and prints its own numbers.

Keeping layout containers for the `dump_ui` tree did not change this noticeably. The release build before that change (44723e8) and the one with it were measured alternately on the same machine, twice each. RSS was the same idle and after clicking:

| Build | RSS, run 1 | RSS, run 2 | Highest peak |
| --- | --- | --- | --- |
| Before | 22.715 MiB (22.691–22.766) | 22.711 MiB (22.680–22.777) | 23.016 MiB |
| With the view tree | 22.734 MiB (22.734–22.832) | 22.719 MiB (22.707–22.824) | 22.832 MiB |

Swipe, scroll, long press and app back handling keep more of each app in memory: every method with code, listener objects, and the scroll positions. The release build before that change (20e8e02) and the current one were measured the same way, alternately, twice each. RSS stayed the same idle and after clicking:

| Build | RSS, run 1 | RSS, run 2 | Highest peak |
| --- | --- | --- | --- |
| Before | 22.816 MiB (22.734–22.820) | 22.738 MiB (22.711–22.773) | 22.820 MiB |
| With gestures | 25.273 MiB (25.273–25.293) | 25.141 MiB (25.125–25.266) | 25.293 MiB |

Measured on 1 January 2027 on the same x86_64 virtual machine, with rustc 1.101.0. The release binary grew from 1057184 bytes to 1125744 bytes.

### Using Agentfone with an MCP client

`--mcp` lets a local MCP client open apps, read the screen, tap, swipe, scroll, long-press, type and press keys, without a window. `--deterministic --seed N` fixes the clock and random stream. `--no-trace` turns off action effects. Put the APKs in a directory and add the runtime to the client as a stdio server. Most clients accept this form; the name of the file depends on the client:

```json
{
  "mcpServers": {
    "agentfone": {
      "command": "/absolute/path/to/runtime/target/release/agentfone",
      "args": ["--mcp", "/absolute/path/to/framework.jar", "/absolute/path/to/apps"]
    }
  }
}
```

The last argument can also be a single APK, which then opens at once. A typical session is `list_apps`, `launch_app`, `dump_ui`, `tap` on the center of a view, `type_text` if it is a text field, then `dump_ui` or `screenshot` to see the result. Action replies include `effects`. `timeline` and `rewind` need deterministic mode. See [the design](../docs/mcp-design.md) for every tool, its arguments and its limits.

CourtCounter MCP memory for the dialog, list and multi-dex change was measured with `measure_window.py --mcp`, alternating the `lite/runtime` release at `b429f75` and this release, twice each, on 1 January 2027. Idle Rss medians were 7.707 and 7.676 MiB before, and 7.719 and 7.770 MiB after. After the score taps, Rss medians were 7.715 and 7.688 MiB before, and 7.734 and 7.789 MiB after. Peak VmHWM was 23.012 and 22.961 MiB before, and 23.051 and 22.918 MiB after. The release binary was 1397280 bytes before and 1424912 bytes after.

The earlier CourtCounter MCP comparison below is unchanged. CourtCounter MCP memory was measured with `measure_window.py --mcp`, alternating the previous `lite/runtime` release and this release, twice each, on 1 January 2027. Idle Rss medians were 7.402 and 7.383 MiB before, and 7.715 and 7.707 MiB after. Peak VmHWM was 22.742 and 22.766 MiB before, and 22.902 and 22.953 MiB after. A separate run of the new release, alternating tracing on and off, measured idle Rss 7.668 and 7.715 MiB with tracing on, and 7.676 and 7.637 MiB with `--no-trace`.

If the client reports that the server failed to start, run the same command in a terminal. Waiting silently for input means that it works. Skipped APKs are named on stderr. Use trusted APKs only, as everywhere in this runtime. Listed apps are not all supported; `launch_app` says so when one cannot start.

To run the end-to-end tests, set `TWO_APK` and `DIALOG_APK` to the TwoActivities and DialogForAlert builds from `compat.sh` (see below):

```sh
export FRAMEWORK=/absolute/path/to/framework.jar COURT_APK="$COURT" TWO_APK=... DIALOG_APK=...
# GESTURES_APK defaults to target/gestures.apk, which test.sh and xml.sh build.
cargo test --locked --test mcp -- --ignored
```

## Additional compatibility probes

Run `bash compat.sh` with the same lab JDK, SDK 35 and Gradle 8.14 as CourtCounter. Source: Google Developer Training, android-fundamentals-apps-v2, a3085245961b11d3372602b47f3891f15d3d1008 (Apache 2.0; image/audio assets CC BY 4.0). Only unmodified `app/src/main` enters the private build harness. It uses AGP 8.11.1, min 21, target 26, support 27.1.1 and constraint-layout 1.1.2 rather than upstream build scripts. Not for installation or distribution. Record each local output hash; archives of APKs are not tracked.

Use `PHONE_TRACE=1 target/release/phone-runtime --ui "$FRAMEWORK" "$APK"` to log method, DEX code-unit offset and opcode. Without trace, the following stdin probes exercise the same bindings as the native window:

- TwoActivities: `click 100 600`, `key 104`, `key 105` displays hi. ASCII keys and backspace only, not an IME. `click 312 600` starts the explicit Activity. Focus the reply field at 100,600, type `edit ok`, then `click 312 600` to return. One same-APK caller, string extras, integer request and result only. Static values are read from the class encoded array before the limited class initializer runs on Activity load. No process-wide class loader, implicit resolution, Binder or lifecycle persistence.
- DialogForAlert: `click 180 361` opens the host-rendered alert using the app's resource IDs. OK and Cancel run the app listeners, which show `Pressed OK` or `Pressed Cancel`. `back` still closes the dialog without running those listeners.
- DroidCafe: tap 48,144 / 48,216 / 48,288. The FAB is drawn and its click starts OrderActivity. The support-v7 bar, included content, PNG resources and persistent Toast substitute are host bindings. No options menu.
- RecyclerView: set `PHONE_BOOT` to a private directory with `core-oj.jar` then `core-libart.jar` from the same API 37 ART APEX javalib. The no-argument boot interpreter executes a straight-line constructor subset, using host Object and empty-array identities. Static state here is scoped to construction, not an ART heap. Unsupported operations reject the app before presenting UI. The support-v7 host binding recognizes the fixture adapter pattern for `LinkedList` and for `ArrayList`, draws every row, and scrolls the list. A row click runs the holder `onClick`. The FAB adds a word. This is not general style resolution or view recycling.
- Multi-dex: UI mode loads `classes.dex`, then `classes2.dex` and later files while they exist. A method runs from the dex that defines its class. `bash multidex.sh` builds `target/multidex.apk`, whose screen text comes from `classes2.dex`.

Framework input must be a trusted local immutable regular file: do not rewrite, truncate or modify its backing storage while running. Stored entries are streamed for ZIP CRC, then mapped read-only with memmap2; compressed entries retain bounded heap decoding. UI startup on the pinned API 37 r6 JAR maps classes.dex and classes4.dex, resolves requested types via sorted type IDs, compares numeric class indices and decodes signatures only for matching names. The framework mappings are dropped before painting. APK bytes and boot jars are still decoded on the heap. `--framework` reports the mapping count (five for the pinned JAR). Use `bash test.sh` to generate fixtures before running the combined suite with `FRAMEWORK`, `PHONE_BOOT`, `RECYCLER_APK` and `TWO_APK` set.

The Mac test host uses accessory activation (visible window but no Dock icon or application menu) and releases allocator caches before AppKit initialization and at first presentation. Measure the event interval separately from startup; a post-click sample is not a peak.

The layout binding covers only flat, parent-aligned ConstraintLayout leaves with earlier sibling anchors; it is not a general solver. Pre-inflation view fields are deferred until the XML is available and checked against the concrete widget type. Use trusted lab APKs only.