import subprocess
import tempfile
import unittest
from pathlib import Path
import check


class Offline(unittest.TestCase):
    def test_recorded_failure(self):
        lines = check.LOG.read_text(errors='replace').splitlines()
        self.assertEqual(check.trace(lines), (404, 779, 786, 787, 788))
        for old, new in [('permissive=0', 'permissive=1'), ('vendor_file:', 'other:'),
                         ('dev="loop3"', 'dev="loop1"'), ('=0: Success', '=-1: Failed'),
                         ('pid=1 ', 'pid=10 '), ('{ getattr }', '{ read }')]:
            self.assertIsNone(check.trace([s.replace(old, new) for s in lines]))
        self.assertIsNone(check.trace(lines[:785] + ['generic_init: generic init first stage started'] + lines[785:]))
        self.assertIsNone(check.trace(lines[:787]))
    def test_source_candidate(self):
        original = check.fstab()
        fixed = check.candidate(original)
        rows = original.splitlines(keepends=True)
        self.assertEqual(rows[1].split(), [check.SRC, check.DST, 'none', 'bind', 'nofail'])
        self.assertEqual(fixed, ''.join(rows[:1] + rows[2:]))
        self.assertNotIn('overlay_remounter', fixed)
        for stale in [fixed, original + rows[1], original.replace('bind', 'ro')]:
            with self.assertRaises(ValueError):
                check.candidate(stale)

    def test_patch_on_disposable_source(self):
        here = Path(__file__).resolve().parent
        original = check.fstab()
        with tempfile.TemporaryDirectory(dir=here) as tmp:
            path = Path(tmp) / check.NAME
            path.write_text(original)
            subprocess.run(['git', 'apply', '--no-index', '-'], cwd=tmp, check=True,
                           input=(here / 'basic.patch').read_bytes())
            self.assertEqual(path.read_bytes(), check.candidate(original).encode())
