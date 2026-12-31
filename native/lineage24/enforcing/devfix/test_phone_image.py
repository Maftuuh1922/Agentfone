import unittest,shlex
from pathlib import Path
class Digitizer(unittest.TestCase):
    def test_allow_apple(self):
        self.assertTrue(Path('phone_image.py').is_file(), 'no VZ touch adapter')
        import phone_image as p
        edit=p.adapt(p.RC)
        self.assertEqual(len(edit),len(p.RC))
        cmds=[shlex.split(l) for l in edit.decode().splitlines() if l.strip() and not l.startswith('#')]
        self.assertIn(['setprop','vendor.tablet2multitouch.device_names','Apple Inc. Virtual USB Digitizer'],cmds)
        self.assertEqual(cmds[-5:],[l.split() for l in p.RC.decode().splitlines()[-5:]])
        with self.assertRaises(ValueError):p.adapt(edit)
    def test_ramdisk(self):
        import sys
        if sys.platform != 'darwin':
            self.skipTest('ramdisk rebuild uses the macOS compression library and local phone-out artifacts')
        import phone_image as p
        from build import c
        import nodes
        self.assertTrue(hasattr(p,'ramdisk'),'missing signed-off first-stage binary')
        data=p.ramdisk()
        b,t=c.split(data);elf=Path('phone-out/generic_init').read_bytes()
        self.assertEqual(nodes.replace(b,elf),b)
        self.assertEqual(b.count(elf),1)
        self.assertEqual(c.digest(elf),p.ELF)
        self.assertIn(b'/vendor/lib64/egl ext4 ro,nodev,nosuid',b)
