# Sensors and GPS

## 2026-12-31 08:57 UTC — scope and host baseline

- Owner `sensors-gps`, `gawai/sensors-gps` base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`: `native/lineage24/gps/`, `scripts/{gps_session,test_gps_session}.py`, `tools/sensors/`, `docs/SENSORS.md` only. Read all notes; no eligible reviewed GPS patch. Reusing GPS Test / Drive Route, Monitor FixGate and the existing Python assessment, not altering pinned APKs or host transfer.
- Baseline: `(cd scripts && python3 -B -m unittest test_gps_session)` passed 2. From `native/lineage24/gps`, `javac --release 11 -d "$w" Route.java RouteTest.java drive/Plan.java drive/PlanTest.java monitor/FixGate.java monitor/FixGateTest.java` then `for t in gps.RouteTest gps.PlanTest receiver.FixGateTest; do java -ea -cp "$w" "dev.gawai.$t"; done` passed; `javac --release 11 -classpath "$api" -d "$w/monitor" monitor/Main.java monitor/FixGate.java` passed with JDK 21, Android 35 jar (`$api`), isolated scratch (`$w`). Use `JAVA_TOOL_OPTIONS` not `-J` in `JDK_JAVAC_OPTIONS` (rejected by javac).
- QA: planned `docs/SENSORS.md` for strict receiver route/stop checks and bounded foreground sensor probe. Need coordinator for same-session Android evidence, denial paths and consent. Prior installed apps opening is not delivery. No APK build, VM, ADB or hardware tests here.
