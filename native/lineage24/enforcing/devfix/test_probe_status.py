import unittest
from disk_probe import boot_ok, driver_flags

class Status(unittest.TestCase):
    def test_visual_evidence(self):
        from disk_probe import frame_change
        self.assertFalse(frame_change([]))
        self.assertFalse(frame_change([b'black']*5))
        self.assertTrue(frame_change([b'first', b'second']))
    def test_content_excludes_title(self):
        from disk_probe import visible_content
        import struct
        header=bytearray(54);header[:2]=b'BM'
        struct.pack_into('<I',header,10,54)
        struct.pack_into('<iiHH',header,18,160,-128,1,32)
        title=b'\xff'*160*8*4
        black=bytes(160*120*4)
        self.assertFalse(visible_content(header+title+black))
        self.assertTrue(visible_content(header+title+black[:32000]+b'\xaa'*44800))
        self.assertFalse(visible_content(b''))
    def test_driver(self):
        self.assertIn('hw_egl=2 ',driver_flags(b'mesa'))
        self.assertIn('hw_egl=1 ',driver_flags(b'angle'))
        with self.assertRaises(ValueError):driver_flags(b'bad')
    def test_boot(self):
        ready=b'enforcing=1 old_enforcing=0\ninit: processing action (sys.boot_completed=1) from (/system/etc/init/hw/init.rc:1)'
        self.assertTrue(boot_ok(ready,0))
        self.assertFalse(boot_ok(ready,-14))
        self.assertFalse(boot_ok(ready.splitlines()[1],0))
        for fault in [b"Service 'surfaceflinger' (pid 1) received SIGSEGV",b'enforcing=0 old_enforcing=1',b'Kernel panic']:
            self.assertFalse(boot_ok(ready+b'\n'+fault,0))
