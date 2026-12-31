# Gawai GPS Monitor — local test receiver

Run `bash build.sh` with JDK 21, Android 35 SDK and Build Tools 35.0.0 in the local development environment. `out/Gawai-GPS-Monitor.apk` is test-signed; subsequent builds print a separate scratch path and use a new key. Never overwrite the pinned pair or present a fresh certificate as an upgrade.

**Scope:** This is a separate package, not part of the transmitter. No network permission, background service, persistence or mock-provider privileges. Only Android GPS fixes marked mock, newer than the start of this subscription, in increasing elapsed-time order, not from the future and at most 5 seconds old count. This cannot attest to which app supplied a fix. A host test or valid signature is not evidence of delivery on Android.

**Manual verification (pending):**

1. On an isolated test device, install both helpers only with explicit user consent. Use one USB volume at a time. In Phone v3 the receiver is a normal local APK via Command-O. In v4 select the corresponding item under Gawai Phone. Eject only after Android finishes each installation.
2. With user consent select Gawai GPS Test as the mock app. Open Test and Monitor side by side; do not select Monitor as the mock app. Launch Monitor first and try the denied permission case. Confirm no subscription. Enable precise foreground location only if approved. Test stops if it is no longer visible.
3. Start Test, then tap Pantau GPS. Require at least 3 fresh fixes, verify motion along the selected route and compare the final coordinates with the sender. Default endpoint: -6.201000, 106.812000. Check ±5 m reported accuracy, not positional truth. Coordinate display expires after 5 s without a new fix. Do not expect callbacks after stop or window dismissal. Check that the screen is only held awake while receiving active fixes.
4. Stop both tests, clear the mock app selection, restore prior location and installation settings as appropriate. Do not use personal accounts or locations. Do not infer GPS hardware or Play Services support.
