import unittest,stage
class Test(unittest.TestCase):
    def test_runner(self):
        s=stage.source()
        for k in ['androidboot.selinux=enforcing','loop.max_loop=5','androidboot.mount_userdata=tmpfs','c.networkDevices=@[]','c.directorySharingDevices=@[]','readOnly:YES','fileHandleForReading:nil'.replace('fileHandle','initWithFileHandle'),'androidboot.seriallogging=hvc0','androidboot.seriallogging.logcat_buffer=crash']:
            self.assertIn(k,s)
        self.assertEqual(s.count('androidboot.vendor.apex.'),4)
        for k in ('permissive','VZUSB','NSWindow','/bin/sh','VZVirtualMachineView'):
            self.assertNotIn(k,s)
    def test_fail(self):
        for s in ('InitFatalReboot:', 'Kernel panic', 'Reboot start, reason:', 'bootstrap-apexd-failed', 'Got shutdown_command', 'generic init first stage started!'*2):
            self.assertTrue(stage.fail(s.encode()))
        self.assertFalse(stage.fail(b'enforcing=1 old_enforcing=0'))
        self.assertTrue(stage.fail(stage.LOG.read_bytes()))
