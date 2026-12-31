import unittest
from readiness import assess
GOOD=b"generic init first stage started!\nenforcing=1 old_enforcing=0\ninit: processing action (sys.boot_completed=1) from (test.rc)\n"
class Gate(unittest.TestCase):
    def test_boot_not_ready(self):
        self.assertEqual(assess(GOOD,0,[]),['launcher','input','gps','stability','storage','adb','network'])
    def test_crashes(self):
        data=GOOD+b"init: Service 'vendor.bluetooth-default' (pid 1) received SIGABRT\n"*4
        self.assertIn('crash:vendor.bluetooth-default',assess(data,0,[]))
        self.assertIn('boot',assess(GOOD+GOOD,0,[]))
    def test_fail_closed(self):
        self.assertIn('boot',assess(GOOD,9,[]))
        self.assertIn('boot',assess(GOOD+b'enforcing=0 old_enforcing=1',0,[]))
        self.assertIn('boot',assess(GOOD.replace(b'generic init first stage started!',b''),0,[]))
