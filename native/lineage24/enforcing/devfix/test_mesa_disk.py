import unittest
class Mesa(unittest.TestCase):
    def test_mount(self):
        from mesa_disk import mount
        row=b'#'+b' '*149+b'\n'
        out=mount(row)
        self.assertEqual(len(out),len(row))
        self.assertEqual(out.split()[:3],[b'/dev/block/vdb',b'/vendor/lib64/egl',b'ext4'])
        self.assertIn(b'ro,',out)
        with self.assertRaises(ValueError):mount(row*2)
