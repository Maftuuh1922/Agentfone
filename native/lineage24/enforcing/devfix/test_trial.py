import unittest
import inspect_dev as d
import build

class Trial(unittest.TestCase):
    def test_source(self):
        src = build.source()
        self.assertEqual(src.replace(' loop.max_loop=5','').replace(build.RD,'enforcing.img'),build.BASE.read_text())
        self.assertEqual(src.count('loop.max_loop=5'),1)
        self.assertEqual(src.count('androidboot.vendor.apex.'),4)
        for item in ('androidboot.selinux=enforcing','readOnly:YES','c.networkDevices=@[]','c.directorySharingDevices=@[]','androidboot.mount_userdata=tmpfs'):
            self.assertIn(item,src)
        self.assertNotIn('permissive',src)
    def test_evidence(self):
        text = build.LOG.read_text()
        self.assertEqual(build.early(text),(list(range(5)),list(range(16))))
        with self.assertRaises(ValueError):
            build.early(text.replace('loop4,target=', 'loop5,target='))
    def test_policy(self):
        rules = '\n'.join(d.policy())
        self.assertIn('u:object_r:loop_device:s0',rules)
        self.assertIn('(allow apexd loop_device (blk_file (ioctl read write',rules)
        self.assertIn('(allow init tmpfs (blk_file (relabelfrom)))',rules)
        self.assertNotIn('(allow init loop_device (blk_file (relabelto',rules)
