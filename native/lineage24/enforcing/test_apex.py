import unittest
import apex
class Profile(unittest.TestCase):
    def test_profile(self):
        args=apex.flags().split()
        self.assertEqual(len(args),4)
        for arg in args:
            prop,value=arg.split('=')
            self.assertTrue(prop.startswith('androidboot.vendor.apex.'))
            self.assertTrue(value.startswith(prop[len('androidboot.vendor.apex.'):] + '.'))
            self.assertTrue(value.endswith('.apex'))
    def test_bootloop(self):
        self.assertTrue(apex.failed(b'bootstrap-apexd-failed'))
        self.assertTrue(apex.failed(b'InitFatalReboot: signal 6'))
        self.assertFalse(apex.failed(b'init second stage started!'))
