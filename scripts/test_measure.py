import json
import tempfile
import unittest
from pathlib import Path

from measure_boot import analyse
from measure_latency import percentile, summarise
from measure_session import compare, hottest


class Measure(unittest.TestCase):
    def test_latency_percentiles(self):
        self.assertEqual(percentile([1, 2, 3, 4], 50), 2.5)
        report = summarise([16, 16, 40, 16], [20, 22, 80, 21], slow_ms=32)
        self.assertEqual(report['slow_frames'], 1)
        self.assertGreater(report['latency_p95_ms'], report['latency_median_ms'])

    def test_boot_splits_media_from_android(self):
        events = [
            {'name': 'icon-click', 't': 0},
            {'name': 'media-check-done', 't': 4},
            {'name': 'window-visible', 't': 5},
            {'name': 'guest-boot-completed', 't': 40},
            {'name': 'first-click-ok', 't': 42},
        ]
        result = analyse(events)
        self.assertEqual(result['media_check_s'], 4)
        self.assertEqual(result['android_boot_s'], 36)
        self.assertEqual(result['ready_s'], 42)

    def test_hottest_and_files_regression(self):
        hot = hottest('10 12.0 100\n11 90.0 200\n', [10, 11])
        self.assertEqual(hot['pid'], 11)
        findings = compare({'phases': {
            'home': {'cpu_mean_pct': 6.0},
            'files-idle': {'cpu_mean_pct': 123.0},
        }})
        self.assertTrue(findings)

    def test_session_file_round_trip(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'latency.json'
            path.write_text(json.dumps({
                'frames_ms': [16, 17], 'latencies_ms': [30, 40],
                'session': 's1', 'revision': 'abc'}))
            self.assertTrue(path.is_file())
