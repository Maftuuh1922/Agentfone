import re
import subprocess
import unittest
from pathlib import Path

class Focus(unittest.TestCase):
    def test_consumer_drains_window_dump(self):
        source = Path(__file__).with_name('touch.h').read_text()
        args = re.search(r'dumpsys window \| (grep [^";]+)', source)[1].split()
        assert args[0] == 'grep' and args[-1] == 'mCurrentFocus'
        with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as p:
            try:
                p.stdin.write(b'mCurrentFocus=Window{app}\n' + b'other entry\n' * 100000)
                p.stdin.close()
                self.assertEqual(p.stdout.read(), b'mCurrentFocus=Window{app}\n')
            except BrokenPipeError:
                self.fail('Window dump consumer exited early')
