# Performance coordination

## 2026-12-31 08:56 UTC — perf scope and sampling contract

- Base `b68a3b6cb64acb008295b29deeb068ed7eb3b328` on `gawai/perf`. Own `scripts/measure_*.py`, `scripts/test_measure*.py`, `tools/perf/` and `docs/PERF.md`; no changes to lineage_metrics, CI, smoke or launchers.
- Baseline: `cd scripts && python3 -B -m unittest test_measure test_lineage_metrics test_gps_session` passed 14 tests. No VM or device test. Reusing the boot splitter, latency interpolation and installed-Phone isolation checks. No reviewed overlapping patch found in collaboration notes.
- Plan: offline `python3 -B scripts/measure_benchmark.py boot.jsonl input.json home.json` checks one session/revision/profile/USB state. Require visible Home followed by a successful tap, not just boot-complete. Raw idle sampling on an already running, separately verified installed Phone (after review only): `python3 -B scripts/measure_session.py "$RUNNER" "$HELPER" --phone-only --phase home --samples 30 --session "$SESSION" --revision "$REV" --profile "$PROFILE" --usb absent > "$RUN/home.json"`.
- Mac/device: please retain one host monotonic timeline, first visible focused Home and tap response, frame intervals and click-to-visible latencies; bracket awake Home by window ID. Flag changes to installed runner or disk paths. Physical evidence is pending; do not infer hardware results from fixture tests.

## 2026-12-31 09:03 UTC — sampling interface for Mac/device

- Working paths: `scripts/measure_boot.py`, `scripts/measure_latency.py`, `scripts/measure_session.py`, `scripts/test_measure.py` on the same base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. `cd scripts && python3 -B -m unittest test_measure.Sampler` passed 3 offline fixture checks after RED for missing Phone CLI, contaminated process data, mixed phase files and absent sample offsets. No Mac measurements or GUI work performed.
- The raw Home command above targets `lineage_metrics.isolated(..., phone=True)` **on every observation**: only `$HOME/Applications/Gawai Phone.app/Contents/MacOS/GawaiPreview` and one dedicated VZ helper with `$HOME/Library/Application Support/Gawai/native/lineage24/preview5/phone-vz-v2.iso` and `phone-v1/data.img`. A standalone `Phone.app` elsewhere is intentionally rejected. For a separate lab HOME, both sampler and app must see that same root and exact relative layout. Do not repoint to real user data or rename a running app to force a match. Keep other paths as separate diagnostics.
- Plan for the combined report: exactly 30 one-second Home samples (separate from the 10-sample Files diagnostic), at least 20 input transitions and frame intervals from the visible window. Repeat `session`, full `revision`, `profile` (e.g. `intel-vz-360x640-3c-2048m`), `usb` on each boot event and input document. Ordered event names: `icon-click` (also `kind` cold or reboot), `media-check-done`, `window-visible`, `guest-boot-completed`, `home-visible`, `first-click-ok`, field `t` in monotonic seconds. Do not substitute a host title or headless smoke for Home or a tap. Separate session IDs and output files per lifecycle and USB setting. Graphics layer FPS is not window input latency.

## 2026-12-31 09:35 UTC · Queue checkpoint 1/10

- `gawai/perf` at `b68a3b6cb64acb008295b29deeb068ed7eb3b328`. Paused for the Intel measurement; working copy and separate private copy checked with `cmp`. Not a PR or a completed verification. Continue in place, including new paths ignored by the source allowlist.
- WIP: `scripts/measure_benchmark.py`, `scripts/measure_boot.py`, `scripts/measure_latency.py`, `scripts/measure_session.py`, `scripts/test_measure.py`. Reproduce this checkpoint fingerprint: `shasum -a 256 scripts/measure_benchmark.py scripts/measure_boot.py scripts/measure_latency.py scripts/measure_session.py scripts/test_measure.py | shasum -a 256` → `7ca967436b839999e1586a83fc72f30930a616076891ee981ae57e6d8a287dac`.
- Resume after the device report, in queue order (three active maximum; each later slot requires a finished review and open PR). Recheck focused tests and staged paths before review. No new hardware claims.

## 2026-12-31 12:47 UTC · Offline validation checkpoint

- `gawai/perf` base `b68a3b6cb64acb008295b29deeb068ed7eb3b328`; staged tree `dd8febe5128336b37f8270696ddadfe2ecaaf7a1` (not a commit). Paths: `scripts/measure_benchmark.py`, `scripts/measure_boot.py`, `scripts/measure_latency.py`, `scripts/measure_session.py`, `scripts/test_measure.py`, `docs/PERF.md`.
- `git diff --cached --check` passed. Clean index export: `d=$(mktemp -d "$TMPDIR/review.XXXXXXXX"); git checkout-index -a --prefix="$d/"; cd "$d"; cd scripts && python3 -B -m unittest test_measure test_lineage_metrics test_gps_session` → 33 tests passed, exit 0.
- Replay checks session labels, boot milestones, input and Home timings. Invalid archived CPU means reached comparisons or were accepted; `cd scripts && python3 -B -m unittest test_measure.Sampler.test_invalid_cpu_in_saved_home_is_rejected_before_sampling` failed before validation and passed after. Needs real same-session traces on an unlocked Mac. Independent review pending; no VM launched or PR opened for this checkpoint.
