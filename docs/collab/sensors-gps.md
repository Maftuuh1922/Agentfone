# Sensors and GPS

## 2026-12-31 08:57 UTC — scope and host baseline

- Owner `sensors-gps`, `gawai/sensors-gps` base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`: `native/lineage24/gps/`, `scripts/{gps_session,test_gps_session}.py`, `tools/sensors/`, `docs/SENSORS.md` only. Read all notes; no eligible reviewed GPS patch. Reusing GPS Test / Drive Route, Monitor FixGate and the existing Python assessment, not altering pinned APKs or host transfer.
- Baseline: `(cd scripts && python3 -B -m unittest test_gps_session)` passed 2. From `native/lineage24/gps`, `javac --release 11 -d "$w" Route.java RouteTest.java drive/Plan.java drive/PlanTest.java monitor/FixGate.java monitor/FixGateTest.java` then `for t in gps.RouteTest gps.PlanTest receiver.FixGateTest; do java -ea -cp "$w" "dev.gawai.$t"; done` passed; `javac --release 11 -classpath "$api" -d "$w/monitor" monitor/Main.java monitor/FixGate.java` passed with JDK 21, Android 35 jar (`$api`), isolated scratch (`$w`). Use `JAVA_TOOL_OPTIONS` not `-J` in `JDK_JAVAC_OPTIONS` (rejected by javac).
- QA: planned `docs/SENSORS.md` for strict receiver route/stop checks and bounded foreground sensor probe. Need coordinator for same-session Android evidence, denial paths and consent. Prior installed apps opening is not delivery. No APK build, VM, ADB or hardware tests here.

## 2026-12-31 09:35 UTC · Queue checkpoint 7/10

- `gawai/sensors-gps` at `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. Paused for the Intel measurement; working copy and separate private copy checked with `cmp`. Not a PR or a completed verification. Continue in place, including new paths ignored by the source allowlist.
- WIP: `native/lineage24/gps/monitor/FixGate.java`, `native/lineage24/gps/monitor/FixGateTest.java`, `scripts/gps_session.py`, `scripts/test_gps_session.py`. Reproduce this checkpoint fingerprint: `shasum -a 256 native/lineage24/gps/monitor/FixGate.java native/lineage24/gps/monitor/FixGateTest.java scripts/gps_session.py scripts/test_gps_session.py | shasum -a 256` → `bff1fe68ce5c1d2516f865e7a3c9f47fa0afb5f87d63c6e6ba5d5684334064e4`.
- Resume after the device report, in queue order (three active maximum; each later slot requires a finished review and open PR). Recheck focused tests and staged paths before review. No new hardware claims.
