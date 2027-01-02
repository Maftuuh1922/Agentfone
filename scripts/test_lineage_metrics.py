import unittest
from lineage_metrics import sample, summary

class Metrics(unittest.TestCase):
    def test_footprint(self):
        from lineage_metrics import footprint
        import os, sys
        if sys.platform != 'darwin': self.skipTest('requires macOS')
        self.assertGreater(footprint(os.getpid()), 0)
        with self.assertRaises(ValueError): footprint(0)
        with self.assertRaises(OSError): footprint(2147483647)
    def test_isolated(self):
        from lineage_metrics import isolated, LAB, ISO
        helper='/System/Library/com.apple.Virtualization.VirtualMachine'
        rows=f'1 1.0 1024 {LAB}\n2 2.0 3072 {helper}'
        self.assertEqual(isolated(rows,[1,2],[ISO]),(3,4))
        for extra in (f'3 0 4 {helper}', '4 0 4 /sdk/qemu-system-x86_64','5 0 4 /bin/Gawai24Lab'):
            with self.assertRaises(ValueError): isolated(rows+'\n'+extra,[1,2],[ISO])
        with self.assertRaises(ValueError): isolated(rows,[2,1],[ISO])
        with self.assertRaises(ValueError): isolated(rows,[1,2],['/other/live.iso'])
        with self.assertRaises(ValueError): isolated(rows,[1,2],[])
    def test_lab_rejects_phone(self):
        from lineage_metrics import LAB, ISO, isolated
        rows=f'1 1 1024 {LAB}\n2 2 1024 /System/Library/com.apple.Virtualization.VirtualMachine\n3 1 1024 /tmp/GawaiPreview'
        with self.assertRaises(ValueError): isolated(rows,[1,2],[ISO])
    def test_phone_ownership(self):
        from lineage_metrics import isolated, PHONE, PHONE_ISO, PHONE_DATA, ISO
        rows=f'1 1 1024 {PHONE}\n2 2 3072 /System/Library/com.apple.Virtualization.VirtualMachine'
        files=[PHONE_ISO, PHONE_DATA]
        self.assertTrue(PHONE.endswith('/Agentfone Phone.app/Contents/MacOS/AgentfonePreview'))
        for name in ('AgentfonePreview', 'GawaiPreview'):
            with self.assertRaises(ValueError):
                isolated(rows+f'\n3 1 1024 /tmp/{name}',[1,2],files,phone=True)
        self.assertEqual(isolated(rows,[1,2],files,phone=True),(3,4))
        for bad in ([ISO,PHONE_DATA],[PHONE_ISO],[PHONE_DATA],[]):
            with self.assertRaises(ValueError): isolated(rows,[1,2],bad,phone=True)
        with self.assertRaises(ValueError): isolated(rows.replace(PHONE,'/tmp/GawaiPreview'),[1,2],files,phone=True)
        with self.assertRaises(ValueError): isolated(rows+'\n5 1 256 /bin/Gawai24Lab',[1,2],files,phone=True)
    def test_exact_pair(self):
        self.assertEqual(sample('1 10.5 1024\n2 101 2048\n3 20 1024', (1,2)), (111.5,3))
    def test_do_not_use_other_vm(self):
        with self.assertRaises(ValueError): sample('1 5 256\n3 3 2048', (1,2))
    def test_duplicates(self):
        with self.assertRaises(ValueError): sample('1 5 256', (1,1))
    def test_peak(self):
        d=summary([(15,100),(10,150),(20,140)])
        self.assertEqual((d['cpu_median_pct'],d['rss_peak_mib']), (15,150))
