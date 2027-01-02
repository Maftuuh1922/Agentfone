# Agentfone Home B11 • offline lab only

Run `bash build.sh` here with the local macOS JDK 21, platform 35 and build-tools 35.0.0. Output: `out/AgentfoneHome.apk` (API 31+, target 35). The build runs ModelTest with assertions, checks the packaged filters, permission, archive and dex, zip alignment and signature. The temporary signing key is deleted on exit. Each rebuild has a different signer; use a fresh disposable lab or revert Home before manually removing an older lab copy. Never distribute this build as an update.

## Manual integration checklist — not executed

1. Verify the APK digest against build.log. Use an authorized disposable offline lab, keep the existing launcher/Quickstep installed, transfer only the APK via USB. User reviews installation in Android Files. No automatic installs or role changes.
2. Smoke open Agentfone Home from the existing drawer. For real HOME behavior the user must select Agentfone Home (`dev.agentfone.home/.Main`) in Settings → Apps → Default apps → Home app. Restore the previous Home before removing the lab launcher.
3. At 360×640 check bars/insets, four columns and two-line ellipsized labels. Check first four alphabetically in dock only, overflow scroll, swipe up from hint/dock or end of grid, tap hint, search by label including dock, clear, Back. Open Files and Settings separately; verify Back, repeated Home, Overview switch and dismiss using Android controls. Check long press → info and cancel uninstall on a disposable app. Check wallpaper after relaunch and keyboard/footer fit. Test changes to installed apps on resume.

## Scope relative to PHONE_HOME.md

Native Android views in dp/sp; exact physical pixels depend on density, fonts and system insets. VM label has its own 28dp strip. Android owns status indicators, navigation, shade and Overview; no fabricated telemetry, cross-app Toast history, task enumeration or forced close. Overview availability depends on system integration. No host engine picker or picker logo. About reports launcher version (not host binary), VM/guest Android and guest-visible total RAM. Wallpaper is launcher-local. Tambah APK shows manual USB instructions only. No host catalog sync, private profile access or live package monitor. One accessible MAIN/LAUNCHER activity per visible package, first result per package; launcher excludes itself. Uninstall requests Android confirmation via REQUEST_DELETE_PACKAGES only; policy or protected apps can prevent removal. No network, storage, private-data or installation permissions. Host tests and artifact inspection do not establish guest behavior.
