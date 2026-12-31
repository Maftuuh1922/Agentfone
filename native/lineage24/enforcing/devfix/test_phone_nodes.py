import unittest
from pathlib import Path
class VZNodes(unittest.TestCase):
    def test_input_nodes(self):
        root=Path('stage3/deferred')
        p=(root/'phone-nodes.patch')
        self.assertTrue(p.exists(), 'uinput still created by first-stage init')
        added=''.join(l for l in p.read_text().splitlines() if l.startswith('+ '))
        for n in ['uinput','rfkill']:
            self.assertIn('devpath == "/dev/'+n+'"',added)
        self.assertNotIn('allow ',added)
