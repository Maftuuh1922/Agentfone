import subprocess
import unittest
from pathlib import Path


class Candidate(unittest.TestCase):
    def test_rebuild(self):
        here = Path(__file__).resolve().parent
        self.assertTrue((here/'candidate.py').is_file(), 'generator missing')
        import candidate as c
        original = c.original()
        image = c.make(original)
        c.validate(original,image)
        self.assertNotEqual(image,original)
        for bad in (original, image[:-1], image[:10]+b'0000'+image[14:]):
            with self.assertRaises(ValueError):
                c.validate(original,bad)
        source = c.runner(image)
        for bad in ('permissive','--lab','GW_ISOLATED','installTouch','readOnly:NO'):
            self.assertNotIn(bad,source)
        for expected in ('androidboot.selinux=enforcing','androidboot.mount_userdata=tmpfs','readOnly:YES','c.networkDevices=@[]','c.directorySharingDevices=@[]'):
            self.assertIn(expected,source)
