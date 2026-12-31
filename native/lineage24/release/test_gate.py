import io, tarfile, unittest, tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent

class Release(unittest.TestCase):
    def test_snapshot(self):
        self.assertTrue((HERE / 'gate.py').is_file(), 'snapshot gate absent')
        import gate
        data = gate.snapshot(HERE.parent)
        with tempfile.TemporaryDirectory(dir=HERE) as d:
            root = Path(d)
            for n in gate.PINS:
                (root/n).write_bytes((HERE.parent/n).read_bytes())
            for n in ['HANDOFF.md','.env','private.py','live.iso','trial','console.log','frame.png']:
                (root/n).write_text('private marker')
            self.assertEqual(data, gate.snapshot(root))
            with tarfile.open(fileobj=io.BytesIO(data)) as tar:
                self.assertEqual(tar.getnames(), sorted(gate.PINS))
                for m in tar:
                    self.assertTrue(m.isfile() and not m.mtime and not m.uname)
            self.assertNotIn(b'private marker', data)
            self.assertNotIn(b'run-66', data)

    def test_rejects_changed_missing_and_link(self):
        import gate
        with tempfile.TemporaryDirectory(dir=HERE) as d:
            root = Path(d)
            first = root / 'README.md'
            with self.assertRaises(FileNotFoundError): gate.snapshot(root)
            first.symlink_to(HERE.parent / first.name)
            with self.assertRaises(ValueError): gate.snapshot(root)
            first.unlink()
            first.write_bytes(b'personal token')
            with self.assertRaises(ValueError): gate.snapshot(root)

    def test_no_overwrite(self):
        import gate
        with tempfile.TemporaryDirectory(dir=HERE) as d:
            dst = Path(d) / 'source.tar'
            gate.save(dst, b'one')
            with self.assertRaises(FileExistsError): gate.save(dst, b'two')
            self.assertEqual(dst.read_bytes(), b'one')

    def test_release_blocked(self):
        import subprocess, sys
        result = subprocess.run([sys.executable, '-B', HERE/'gate.py','--strict'], capture_output=True, text=True)
        self.assertEqual(result.returncode, 2, result.stderr)
        for key in ['LICENSE', 'SIGNING', 'ENFORCING', 'APPROVAL', 'ROM']:
            self.assertIn('BLOCK ' + key, result.stdout)
