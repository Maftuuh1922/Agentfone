import unittest
import xml.etree.ElementTree as ET
from vz_profile import edits, adapt

class VZProfile(unittest.TestCase):
    def test_exact_patches_only(self):
        end = 0
        for off, old, new in edits:
            self.assertGreaterEqual(off, end)
            end = off + len(old)
            self.assertEqual(len(old), len(new))
            self.assertEqual(adapt(off, old), new)
            with self.assertRaises(ValueError):
                adapt(off, old[:-1] + b'!')
            with self.assertRaises(ValueError):
                adapt(off+1, old)

    def test_no_physical_probes(self):
        bt, ppi, feature, manifest = [new for _, _, new in edits]
        for rc in (bt, ppi):
            self.assertNotIn(b'start vendor.',rc)
            self.assertIn(b'disabled',rc.split())
        self.assertIn(b'group bluetooth',bt)
        self.assertIn(b'setprop ro.sf.lcd_density ${ro.boot.lcd_density}',ppi)
        for root, xml in ((b'permissions',feature),(b'manifest',manifest)):
            doc=ET.fromstring(b'<'+root+b'>'+xml+b'</'+root+b'>')
            self.assertEqual(len(doc),0)
