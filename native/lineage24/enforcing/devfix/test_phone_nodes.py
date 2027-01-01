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

    def test_zram_deferred_without_deferring_boot_disks(self):
        lines=Path('stage3/deferred/phone-nodes.patch').read_text().splitlines()
        added=[line[1:].strip() for line in lines if line.startswith('+ ')]
        self.assertEqual([line for line in added if '/dev/block' in line],
                         ['if (block && devpath == "/dev/block/zram0") return;'])
        self.assertNotIn('allow ', '\n'.join(added))
