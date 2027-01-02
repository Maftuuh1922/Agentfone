import unittest
import xml.etree.ElementTree as ET
from vz_profile import edits, adapt

class VZProfile(unittest.TestCase):
    def test_softpipe_boot(self):
        from finger_image import boot_config
        def phase(trigger, command):
            return (b'on ' + trigger + b'\n' + b''.join(
                b'    mkdir /metadata/aconfig' + path + b' root system\n'
                for path in (b' 0775', b'/flags 0770', b'/maps 0775', b'/boot 0775'))
                + b'    exec_start ' + command + b'system_aconfigd_platform_init\n')
        original = phase(b'early-init', b'early_') + b'\n' + phase(b'post-fs', b'')
        result = boot_config(original)
        self.assertEqual(len(result), len(original))
        lines = result.splitlines()
        self.assertEqual(lines.pop(1), b'setprop service.sf.prime_shader_cache 0')
        self.assertEqual(lines, [line.strip() for line in original.splitlines()])
        for bad in (original[:-1], original.replace(b'0775', b'0770'), result):
            with self.assertRaises(ValueError):
                boot_config(bad)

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
