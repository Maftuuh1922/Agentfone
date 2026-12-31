# On-device verification

Host tests cannot close the Build 8 open-work list. After building on an Intel
Mac, record one session id and one git revision, then collect:

1. CPU samples for Home, Files idle, and Files scroll, with and without USB
   (`scripts/measure_session.py`).
2. Frame interval and click-to-change latency (`scripts/measure_latency.py`).
3. Cold boot and reboot time from icon click to first successful tap
   (`scripts/measure_boot.py`).
4. Recents: open two apps, press the rail button and Command-2, pick the other
   card, return without losing position. The host now sends Option-Tab.
5. Pointer: enter/leave, drag, menus, resize, pause/resume, four corners.
6. Scroll: Files, Settings, a long list. Volume must not change unless the
   volume option is on.
7. Sleep: Keep screen on for testing, restore, wake without inserting text.
8. GPS: select GPS Test or GPS Drive as the mock app yourself, grant Monitor
   precise location yourself, collect three fresh mock fixes.
9. Close the window and confirm Android shutdown is requested before the Mac
   process exits. Repeat with a copied data disk. USB transfer must block close.
10. Apple Silicon: the universal app opens and refuses the x86_64 VZ guest.
10. Clean-account install using `scripts/doctor.sh` and the media guide.

Store the JSON outputs next to the serial log. `readiness.py` must see the
same session id for every claimed check. Do not mix Build 8 logs with a later
binary.
