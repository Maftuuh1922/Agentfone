# Compatibility

Lite headless run of CourtCounter plus 30 F-Droid APKs. Reproduce with `scripts/compat_run` after `FRAMEWORK` and `COURT` are set. The script downloads each APK, checks sha256, then launches, screenshots, taps up to three controls, and sends back.

Before the loader fixes, 1 of 31 apps started (CourtCounter). After the fixes, 3 run fully, 1 starts and stops on the first tap, and 27 still fail at launch.

| App | Version | Source | Status | First blocker |
| --- | --- | --- | --- | --- |
| CourtCounter | 1.0 | repo sample | jalan penuh | |
| Notes | 142 | https://f-droid.org/repo/org.billthefarmer.notes_142.apk | sebagian | tap stops on a missing framework call after the layout is shown |
| Shorty | 116 | https://f-droid.org/repo/org.billthefarmer.shorty_116.apk | jalan penuh | |
| Signal Generator | 137 | https://f-droid.org/repo/org.billthefarmer.siggen_137.apk | jalan penuh | |
| Diary | 1106 | https://f-droid.org/repo/org.billthefarmer.diary_1106.apk | gagal | static field encoding |
| Currency | 158 | https://f-droid.org/repo/org.billthefarmer.currency_158.apk | gagal | filled-new-array and object constructors in `<clinit>` |
| Editor | 198 | https://f-droid.org/repo/org.billthefarmer.editor_198.apk | gagal | onCreate ends before setContentView |
| Tuner | 158 | https://f-droid.org/repo/org.billthefarmer.tuner_158.apk | gagal | static field encoding |
| Scope | 140 | https://f-droid.org/repo/org.billthefarmer.scope_140.apk | gagal | onCreate ends before setContentView |
| Stopwatch | 8 | https://f-droid.org/repo/com.github.muellerma.stopwatch_8.apk | gagal | manifest has no launcher activity |
| Coffee | 47 | https://f-droid.org/repo/com.github.muellerma.coffee_47.apk | gagal | Kotlin reflection in `<clinit>` |
| Tabletop Tools | 30 | https://f-droid.org/repo/com.github.muellerma.tabletoptools_30.apk | gagal | onCreate ends before setContentView |
| Fossify Notes | 13 | https://f-droid.org/repo/org.fossify.notes_13.apk | gagal | onCreate ends before setContentView |
| Fossify Clock | 10 | https://f-droid.org/repo/org.fossify.clock_10.apk | gagal | onCreate ends before setContentView |
| Privacy Friendly Dicer | 101 | https://f-droid.org/repo/org.secuso.privacyfriendlydicer_101.apk | gagal | Kotlin application model in splash onCreate |
| Privacy Friendly Notes | 105 | https://f-droid.org/repo/org.secuso.privacyfriendlynotes_105.apk | gagal | onCreate ends before setContentView |
| Privacy Friendly To-Do | 103 | https://f-droid.org/repo/org.secuso.privacyfriendlytodolist_103.apk | gagal | activity `<init>` |
| Notepad | 122 | https://f-droid.org/repo/com.farmerbb.notepad_122.apk | gagal | obfuscated library call in activity `<init>` |
| Catima | 1010 | https://f-droid.org/repo/me.hackerchick.catima_1010.apk | gagal | activity `<init>` |
| Clock | 26 | https://f-droid.org/repo/com.bnyro.clock_26.apk | gagal | activity `<init>` |
| Etar | 59 | https://f-droid.org/repo/ws.xsoh.etar_59.apk | gagal | activity `<init>` |
| Markor | 164 | https://f-droid.org/repo/net.gsantner.markor_164.apk | gagal | activity `<init>` |
| Flashlight | 66 | https://f-droid.org/repo/com.simplemobiletools.flashlight_66.apk | gagal | onCreate ends before setContentView |
| Sudoku | 101 | https://f-droid.org/repo/org.secuso.privacyfriendlysudoku_101.apk | gagal | launcher load |
| Memory | 100 | https://f-droid.org/repo/org.secuso.privacyfriendlymemory_100.apk | gagal | launcher load |
| Minesweeper | 100 | https://f-droid.org/repo/org.secuso.privacyfriendlyminesweeper_100.apk | gagal | onCreate ends before setContentView |
| Yahtzee | 100 | https://f-droid.org/repo/org.secuso.privacyfriendlyyahtzeedicer_100.apk | gagal | launcher load |
| Interval Timer | 100 | https://f-droid.org/repo/org.secuso.privacyfriendlyintervaltimer_100.apk | gagal | launcher load |
| Ruler | 100 | https://f-droid.org/repo/org.secuso.privacyfriendlyruler_100.apk | gagal | launcher load |
| Board Game Clock | 101 | https://f-droid.org/repo/org.secuso.privacyfriendlyboardgameclock_101.apk | gagal | onCreate ends before setContentView |
| Solitaire | 4 | https://f-droid.org/repo/org.secuso.privacyfriendlysolitaire_4.apk | gagal | launcher load |

The cheap fixes that raised the start count were AndroidX activity parents, activity aliases, longer UTF-8 DEX strings, dex 037 and 039, instance field writes, SharedPreferences defaults, private activity methods, and layout widgets the inflater used to reject.

## Network and location

The same 31 apps were run again after the network toggle and the location service. The pass count did not change. Notes, Diary, Currency, and Markor declare `INTERNET`. Diary also declares a location permission. Notes still starts and stops on a later tap. Diary, Currency, and Markor still fail before any network or location call. No catalog app moved to a passing status because of network or location.

The fixtures that do pass are `runtime/net` and `runtime/loc`, built by `runtime/radio.sh`. With the toggle off, the network fixture shows `offline` and the effects log records the refused request. With the toggle on, it reads `200 hello` from a local HTTP server. Deterministic mode records that response, rewinds, and replays it after the server stops. A local HTTPS server is covered by the radio unit test. The location fixture shows a fix set through MCP, and a two-point GPX route advances on the next launch.
