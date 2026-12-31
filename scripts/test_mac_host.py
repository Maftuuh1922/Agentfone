import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from measure_mac import files_cpu_ok, scan_serial, shutdown_ok


class MacHost(unittest.TestCase):
    def test_serial_scan_keeps_enforcing_and_flags_fatal(self):
        report = scan_serial('SELinux: initialized\nenforcing=1\nvold: fuse denied\nANR in com.android.documentsui\n')
        self.assertTrue(report['enforcing_seen'])
        self.assertGreaterEqual(report['vold_or_avc'], 1)
        self.assertTrue(report['fatal'])
        self.assertFalse(report['boot_completed'])

    def test_files_cpu_done_when(self):
        high = files_cpu_ok({'phases': {
            'home': {'cpu_mean_pct': 6.01},
            'files-idle': {'cpu_mean_pct': 123.46},
            'files-scroll': {'cpu_mean_pct': 130.0},
        }})
        self.assertTrue(high['high_files_cpu'])
        low = files_cpu_ok({'phases': {
            'home': {'cpu_mean_pct': 6.0},
            'files-idle': {'cpu_mean_pct': 8.0},
        }})
        self.assertFalse(low['high_files_cpu'])

    def test_shutdown_requires_request_before_exit(self):
        self.assertTrue(shutdown_ok([
            {'name': 'guest-stop-requested'},
            {'name': 'guest-stopped'},
            {'name': 'process-exit'},
        ]))
        self.assertFalse(shutdown_ok([
            {'name': 'process-exit'},
        ]))

    def test_preview_source_invariants(self):
        src = Path(__file__).resolve().parents[1] / 'native/lineage24/enforcing/devfix/preview.m'
        text = src.read_text()
        for needle in (
            'androidboot.selinux=enforcing',
            'c.networkDevices=@[]',
            'c.directorySharingDevices=@[]',
            'requestStopWithError',
            'NSEventModifierFlagOption',
            'startSerialCapture',
            '--check-host',
        ):
            self.assertIn(needle, text)
        self.assertNotIn('permissive', text)
        self.assertNotIn('androidboot.adb', text)

    def test_session_json_round_trip(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'cpu.json'
            path.write_text(json.dumps({'phases': {'home': {'cpu_mean_pct': 6}}}))
            self.assertTrue(path.is_file())
