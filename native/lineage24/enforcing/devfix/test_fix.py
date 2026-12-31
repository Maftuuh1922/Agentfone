import unittest
import inspect_dev as d

class Test(unittest.TestCase):
    def test_local(self):
        elf = d.local()
        self.assertEqual(elf[:6],b'\x7fELF\x02\x01')
        self.assertIn(b'/dev/block/',elf)
        self.assertIn(b'generic init first stage started',elf)
        self.assertEqual(d.c.digest(elf),'ff4d2e88aeacb6aafc988ce8fb481c3f0da4e8d4d87f96b290a5ace2bbdd86b0')
        self.assertIn(b'mount("tmpfs", "/dev", "tmpfs", MS_NOSUID, "mode=0755") failed',elf)
