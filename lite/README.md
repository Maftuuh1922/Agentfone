# Gawai Lite — macOS DEX experiment
Independent implementation inspired by https://github.com/zhinea/tinydroid (architecture only). No upstream source, binaries or framework included. Does not modify the VM backend.

Run `bash build.sh` on the development Mac. Requires Rust, Xcode CLI tools, local JDK 21 and Android SDK 35. Builds a single unsigned fixture APK and compares its classes.dex with the embedded D8 output. A narrow Rust decoder follows straight-line onCreate/onClick text writes; AppKit supplies the button and dispatch. No general APK loader, class resolution, JNI, sandbox, Android framework, ADB or Flutter. Only for this trusted fixture. Do not load third party binaries.

`out/Gawai Lite Demo.app/Contents/MacOS/GawaiLite` with `--test` drives the native button and samples Mach task_info after clicking. Not peak or steady-state memory and not comparable to a Linux multi-app benchmark.
