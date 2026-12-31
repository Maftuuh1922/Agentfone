import unittest
import ro_vendor as ro
class Vendor(unittest.TestCase):
    def test_only_vendor(self):
        text=ro.c.check.fstab().encode()
        old=ro.c.edit(text)
        new=ro.readonly(old)
        self.assertEqual(len(old),len(new))
        self.assertEqual(old.splitlines()[:4],new.splitlines()[:4])
        self.assertNotIn(b'vendor-overlayfs-upperdir',new)
        with self.assertRaises(Exception): ro.readonly(new)
