# Gawai GPS Test — isolated Android QA helper

Build: `bash build.sh` from this directory in the Gawai Mac development environment. The local APK is test-signed with a fresh key per build. Do not use the test key for publication. This is an optional separate Android application, not a GNSS HAL or a direct connection to the VZ guest.

For an authorized Android 12+ test device without personal data, install the APK and choose Gawai GPS Test under Developer options → Select mock location app. Enable location. Use split screen with the receiving app, keep the test activity visible, and start a short two-point route. Confirm the recipient sees marked mock fixes and the endpoint, then stop and deselect the mock app. This changes the device-wide GPS test provider, not a single target app. No networking, background service or mock concealment. If testing is interrupted, deselect the mock app and verify real location has resumed before reuse. Do not grant mock permissions automatically.

Host coverage only: validation, endpoints, interpolation, date line, APK build and signature. Still required: Android app-op denial, GPS listener readback, route timing, cleanup after stop, and an installation path in Gawai Native. The native offline preview does not ship ADB or load this APK.

The staged Gawai Phone USB v3 host now bundles the pinned test APK as read-only USB media (see ../enforcing/devfix/PHONE.md). No verified Android installation yet. Rebuilding with a fresh key invalidates the host pin and is not a same-signature update.

2026-12-31: installed Phone v3 verified USB transfer through Android Files > GAWAI > INSTALL.APK up to the unknown-app warning. Install and location verification remain pending user action.
