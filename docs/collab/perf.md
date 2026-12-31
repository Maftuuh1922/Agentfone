# Performance coordination

## 2026-12-31 08:56 UTC — perf scope and sampling contract

- Base `b68a3b6cb64acb008295b29deeb068ed7eb3b328` on `gawai/perf`. Own `scripts/measure_*.py`, `scripts/test_measure*.py`, `tools/perf/` and `docs/PERF.md`; no changes to lineage_metrics, CI, smoke or launchers.
- Baseline: `cd scripts && python3 -B -m unittest test_measure test_lineage_metrics test_gps_session` passed 14 tests. No VM or device test. Reusing the boot splitter, latency interpolation and installed-Phone isolation checks. No reviewed overlapping patch found in collaboration notes.
- Plan: offline `python3 -B scripts/measure_benchmark.py boot.jsonl input.json home.json` checks one session/revision/profile/USB state. Require visible Home followed by a successful tap, not just boot-complete. Raw idle sampling on an already running, separately verified installed Phone (after review only): `python3 -B scripts/measure_session.py "$RUNNER" "$HELPER" --phone-only --phase home --samples 30 --session "$SESSION" --revision "$REV" --profile "$PROFILE" --usb absent > "$RUN/home.json"`.
- Mac/device: please retain one host monotonic timeline, first visible focused Home and tap response, frame intervals and click-to-visible latencies; bracket awake Home by window ID. Flag changes to installed runner or disk paths. Physical evidence is pending; do not infer hardware results from fixture tests.
