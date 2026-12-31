import unittest, evidence as e

class Media(unittest.TestCase):
    def test_stock(self):
        files=e.ramdisk()
        self.assertIn('system/bin/generic_init',files)
        self.assertIn('system/etc/ueventd.ramdisk.rc',files)
        self.assertFalse(any(p.endswith(('virtio-gpu.ko','virtio_gpu.ko')) for p in files))
        self.assertNotIn(b'virtio_gpu',files['lib/modules/modules.alias'])
        self.assertIn(b'modalias_handling_delay_ms',files['system/bin/generic_init'])

    def test_iso(self):
        with (e.c.check.CACHE/'live.iso').open('rb') as f,e.mmap.mmap(f.fileno(),0,access=e.mmap.ACCESS_READ) as m:
            self.assertEqual(e.hashlib.sha256(m).hexdigest(),e.probe.ISO)
            s=e.dlkm(m,b'system_dlkm.img')
            self.assertTrue(e.probe.Node(s,s.root).data().endswith(b'...etc'))
            with self.assertRaises(ValueError):s.lookup('lib/modules')
            v=e.dlkm(m)
            load=lambda name:v.lookup('lib/modules/'+name).data()
            self.assertIn(b'alias virtio:d00000010v* virtio_gpu',load('modules.alias').splitlines())
            self.assertNotRegex(load('modules.load'),rb'virtio[-_]gpu')
            self.assertNotRegex(load('modules.softdep'),rb'virtio[-_]gpu')
            self.assertEqual(len([line for line in load('modules.dep').splitlines() if b'virtio-gpu.ko' in line]),1)
            self.assertIn(b'parm=modeset:',load('virtio-gpu.ko'))
            with self.assertRaises(ValueError):load('modules.blocklist')
