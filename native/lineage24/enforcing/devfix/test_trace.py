import unittest
from trace_boot import Trace
class TestTrace(unittest.TestCase):
    def test_stream(self):
        log=b"Service 'surfaceflinger' (pid 123) received SIGSEGV\r\n"
        for i in range(len(log)):
            t=Trace();t.feed(log[:i]);t.feed(log[i:]);t.feed(log);self.assertFalse(t.stop)
            t.feed(log);self.assertTrue(t.stop);self.assertEqual(t.crashes,3)
    def test_early_stop(self):
        t=Trace(); t.feed(b'Kernel pa');t.feed(b'nic');self.assertTrue(t.stop)
        t=Trace(); t.feed(b'generic init first stage started!\n'*2);self.assertTrue(t.stop)
    def test_bounds(self):
        t=Trace();t.feed(b'x'*65537);self.assertTrue(t.stop)
