import unittest
from pathlib import Path
import subprocess


class Media(unittest.TestCase):
    def test_iso(self):
        p = subprocess.run(['python3','-B','probe.py'], capture_output=True, text=True, cwd=Path(__file__).parent)
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn('/system/xbin/overlay_remounter ', p.stdout)
        self.assertIn('u:object_r:vendor_file:s0', p.stdout)
        self.assertIn('57218290 0o100755 646232 u:object_r:system_file:s0',p.stdout)
        self.assertIn('6297168 0o100755 51808 u:object_r:vendor_file:s0',p.stdout)
        self.assertIn('5dbefaf6048e5cbae3b1f865b7a75a0b9f5b2c3b1159c4661654f8a072ddf8fd PT_INTERP False',p.stdout)
        self.assertIn('397d1f52d2d94f9e70b9d25f7250192854c2db3bc21eb6b62e38b5a0ba36f5dd PT_INTERP True',p.stdout)
        self.assertIn('kernel -> system_file: (allow coredomain system_file (file (read getattr map execute open)))',p.stdout)
        self.assertIn('/second_stage_resources/overlay_remounter u:object_r:overlay_remounter_exec:s0',p.stdout)
        self.assertEqual(2,p.stdout.count('ELF64'))
