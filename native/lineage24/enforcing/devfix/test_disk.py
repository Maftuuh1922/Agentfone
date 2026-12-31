import unittest,struct,zlib
class Disk(unittest.TestCase):
 def test_angle_only(self):
    from disk_probe import egl_property
    self.assertEqual(egl_property(),bytes([10,29,10,20])+b'persist.graphics.egl'+bytes([18,5])+b'angle')
 def test_gpt(self):
    from disk_probe import table
    front,back=table(1024*2048)
    self.assertEqual(front[512:520],b'EFI PART')
    self.assertEqual(back[-512:-504],b'EFI PART')
    self.assertEqual(front[1024:],back[:-512])
    self.assertEqual(zlib.crc32(front[1024:]),struct.unpack_from('<I',front,600)[0])
    self.assertEqual(struct.unpack_from('<Q',front,1056)[0],2048)
    self.assertEqual(front[1080:1096].decode('utf-16le'),'userdata')
