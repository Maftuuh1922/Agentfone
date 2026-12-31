import unittest
from netcheck import lease
class TestLease(unittest.TestCase):
    def test_match(self):
        record = "{\nhw_address=1,a:0:3:bc:d:ef\nip_address=192.168.64.5\nlease=0x100\n}"
        mac = '0a:00:03:bc:0d:ef'
        self.assertEqual(lease(record, mac, 100), '192.168.64.5')
        self.assertIsNone(lease(record, mac, 256))
        self.assertIsNone(lease(record, '0a:00:03:bc:0d:ee', 100))
        self.assertIsNone(lease(record.replace('192.168.64.5','8.8.8.8'), mac, 100))
