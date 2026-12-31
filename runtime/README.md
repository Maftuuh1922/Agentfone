# Single-process Activity probe (Mac Intel)

Only run locally built fixtures. Not a sandbox, installer, DEX verifier, or general Android implementation. No third-party APKs. From `runtime/`, set `ANDROID_HOME` to an SDK with `platforms;android-37.0` and `build-tools;37.0.0`, put JDK 21 and stable Cargo on PATH, and use a private writable TMPDIR. Requires zip and Python 3.

```sh
bash test.sh
cargo build --release --locked
target/release/phone-runtime target/hello.apk
python3 measure.py
```

`test.sh` builds three unsigned fixtures before Cargo integration tests. The control changes the greeting; a second control replaces setContentView with unsupported finish. `measure.py` checks stdout before sampling a waiting process retaining the DEX and output, not an active render loop. Each row contains ten macOS RUSAGE_INFO_V0 pairs [resident, physical footprint] in bytes. Two fixtures are not two independent Android apps. Do not extrapolate to product memory.

The known entry class is fixed. The Rust probe loads stored classes.dex (038), resolves the constructor and onCreate by class data and descriptor, and interprets a straight-line subset of register instructions. Host bindings model a single TextView; setContentView produces terminal text, not pixels. The APK targets API 37 but uses no API-37-only features. No manifest dispatch, signature checks, ART, JNI, Binder, permissions, resources, input or GPU. Unsupported opcodes fail; malformed inputs are outside scope. No tinydroid code, assets or text used. Format references: [DEX](https://source.android.com/docs/core/runtime/dex-format), [instructions](https://source.android.com/docs/core/runtime/dalvik-bytecode).
