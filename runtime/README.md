# Single-process Activity probe (Mac Intel)

Only run locally built fixtures. Not a sandbox, installer, DEX verifier, or general Android implementation. No third-party APKs. From `runtime/`, set `ANDROID_HOME` to an SDK with `platforms;android-37.0` and `build-tools;37.0.0`, put JDK 21 and stable Cargo on PATH, and use a private writable TMPDIR. Requires zip and Python 3.

```sh
bash test.sh
cargo build --release --locked
target/release/phone-runtime target/hello.apk
python3 measure.py
```

`test.sh` builds four unsigned fixtures before Cargo integration tests. The control changes the greeting; a second control replaces setContentView with unsupported finish. `measure.py` checks stdout before sampling a waiting process retaining the DEX and output, not an active render loop. Each row contains ten macOS RUSAGE_INFO_V0 pairs [resident, physical footprint] in bytes. Two fixtures are not two independent Android apps. Do not extrapolate to product memory.

For the initial text-only probe the known entry class is fixed. The original CLI path loads stored classes.dex (038), resolves the constructor and onCreate by class data and descriptor, and interprets a straight-line subset of register instructions. Host bindings model a single TextView; setContentView produces terminal text, not pixels. The APK targets API 37 but uses no API-37-only features. No manifest dispatch, signature checks, ART, JNI, Binder, permissions, resources, input or GPU. Unsupported opcodes fail; malformed inputs are outside scope. No tinydroid code, assets or text used. Format references: [DEX](https://source.android.com/docs/core/runtime/dex-format), [instructions](https://source.android.com/docs/core/runtime/dalvik-bytecode).
## Stage 2: one controlled Activity on Linux and macOS

Use only your own trusted, read-only system image. Extract `/system/framework/framework.jar` from AOSP SDK `system-images;android-37.0;default;x86_64` revision 6. Do not use the SDK stubs or commit the jar. Tested SHA-256 `794ee9ee8f81db1ab1c14e3fe54d478f04a072a19c8336feee653a3297359653`. Requires stored DEX files and the matching TextView implementation. The code is not a validator for arbitrary APKs or jars.

```sh
# After bash test.sh and the release build above:
export FRAMEWORK=/absolute/path/to/framework.jar
cargo test --locked -- --include-ignored
target/release/phone-runtime --framework "$FRAMEWORK"
# Linux: DejaVuSans.ttf from fonts-dejavu-core; save requires new paths.
printf 'save a.png\nclick 180 400\nsave b.png\n' | target/release/phone-runtime --ui "$FRAMEWORK" target/ui.apk
# Linux measurement; use a fresh target without before.png or after.png
python3 measure_linux.py >samples.jsonl
# On an unlocked Mac with supplemental Arial and an interactive desktop:
target/release/phone-runtime --window "$FRAMEWORK" target/ui.apk
```

`--ui` and `--window` share a CPU framebuffer. Only this fixture's three widgets, fixed geometry and ASCII are supported. Label and listener come from APK code, not a manifest resolver. The interpreter resolves host calls against the jar, executes the platform TextView.getText path with translation off, and uses explicit host bindings for constructors, lifecycle, setters and layout. After onCreate only the DEX defining TextView is retained. No Android system server, Binder, JNI, GPU acceleration or full framework execution. CI does not download the system image; the two ignored device-lab tests require that jar. Instabox measurements use the entire process after redraw, not startup peak or VM memory. No tinydroid code or assets used.
