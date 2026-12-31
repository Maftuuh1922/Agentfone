# Gawai GPS Test — isolated Android QA helper

Build: `bash build.sh` from this directory in the Gawai Mac development environment. The local APK is test-signed with a fresh key per build. Do not use the test key for publication. This is an optional separate Android application, not a GNSS HAL or a direct connection to the VZ guest.

For an authorized Android 12+ test device without personal data, install the APK and choose Gawai GPS Test under Developer options → Select mock location app. Enable location. Use split screen with the receiving app, keep the test activity visible, and start a short two-point route. Confirm the recipient sees marked mock fixes and the endpoint, then stop and deselect the mock app. This changes the device-wide GPS test provider, not a single target app. No networking, background service or mock concealment. If testing is interrupted, deselect the mock app and verify real location has resumed before reuse. Do not grant mock permissions automatically.

## Gawai Phone integration

The [native host](../enforcing/devfix/preview.m) uses read-only USB media to transfer the pinned APKs. Rebuilding a helper with a fresh key changes its hash and is not a same-signature update. The [build script](../enforcing/devfix/preview.sh) packages GPS Test, [Monitor](monitor/README.md) and [Drive](drive/README.md).

GPS Test and Monitor have been installed on the test phone. End-to-end delivery still needs verification: select GPS Test as the mock location app, confirm Monitor receives fresh marked fixes at both ends of the route, then stop the test and verify cleanup. A sender status message alone is not a pass.
