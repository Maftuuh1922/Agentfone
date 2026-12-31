import unittest
from pathlib import Path
import run

class Monitor(unittest.TestCase):
    def test_enforcing_evidence(self):
        denied = b'avc: denied { getattr } for pid=1 comm="init" path="/system/xbin/overlay_remounter" scontext=u:r:kernel:s0 tcontext=u:object_r:vendor_file:s0 tclass=file permissive=0'
        self.assertTrue(run.overlay_denial(denied))
        for alternative in [denied.replace(b'permissive=0',b'permissive=1'), denied.replace(b'pid=1 ',b'pid=10 '),denied.replace(b'vendor_file',b'system_file'),denied.replace(b'getattr',b'execute')]:
            self.assertFalse(run.overlay_denial(alternative))
    def test_watchdog_excludes_image_hashing(self):
        self.assertFalse(run.expired(371, 18))
        self.assertTrue(run.expired(389, 18))
        self.assertTrue(run.expired(61, None))
        self.assertTrue(run.expired(415, 58))
    def test_android_ready(self):
        self.assertFalse(run.ready(b'init: starting service bootanim'))
        self.assertTrue(run.ready(b'init: processing action (sys.boot_completed=1) from (/system/etc/init/hw/init.rc:1288)'))
        self.assertFalse(run.ready(b'init: processing action (sys.boot_completed=1) from (x)\nInitFatalReboot: signal 6'))
    def test_real_failure(self):
        log=run.CACHE/'run-66l1ro4f'/'serial.log'
        if not log.exists(): self.skipTest('local capture absent')
        self.assertEqual(run.failure(log.read_bytes()), 'overlay_remounter: permission denied')
    def test_start_is_not_failure(self):
        self.assertIsNone(run.failure(b'generic init first stage started!'))
    def test_restart(self):
        self.assertEqual(run.failure(b'generic init first stage started!\n'*2),'boot loop')
