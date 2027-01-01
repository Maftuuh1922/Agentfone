import os, struct, subprocess, unittest, tempfile, zipfile, shutil
from pathlib import Path

def rustc():
    found = shutil.which('rustc')
    if found:
        return found
    cargo = Path.home()/'.cargo/bin/rustc'
    if cargo.is_file():
        return str(cargo)
    raise unittest.SkipTest('rustc missing')

def write_apk(path, payload=b'gawai-fixture'):
    with zipfile.ZipFile(path, 'w') as archive:
        archive.writestr('AndroidManifest.xml', payload)
    return path

def fsck(part):
    for cmd in (['/sbin/fsck_msdos','-n',str(part)], ['fsck.fat','-n',str(part)], ['fsck.vfat','-n',str(part)]):
        if Path(cmd[0]).exists() or shutil.which(cmd[0]):
            subprocess.run(cmd, check=True)
            return
    # Structural checks above already ran; fsck is optional on minimal hosts.

class TestDisk(unittest.TestCase):
    def setUp(self):
        self.assertTrue(Path('apk_disk.rs').is_file(), 'Missing isolated Rust APK image writer')
        tmp = os.environ.get('TMPDIR') or tempfile.gettempdir()
        self.d=tempfile.TemporaryDirectory(dir=tmp);self.addCleanup(self.d.cleanup)
        self.root=Path(self.d.name);self.exe=self.root/'apk-disk'
        subprocess.run([rustc(),'--edition=2021','--cfg','cli','-Dwarnings','apk_disk.rs','-o',self.exe],check=True)
        self.src=write_apk(self.root/'Gawai-GPS-Test.apk', b'test-apk')
        self.monitor=write_apk(self.root/'Gawai-GPS-Monitor.apk', b'monitor-apk')
    def test_filesystem(self):
        self.check_volume(self.src)
    def test_monitor(self):
        self.assertIn('Gawai-GPS-Monitor.apk',Path('preview.sh').read_text(), 'missing receiver in bundle')
        self.assertIn('Kirim Agentfone GPS Monitor',Path('preview.m').read_text(), 'missing receiver action')
        self.check_volume(self.monitor)
    def check_volume(self,src):
        image=self.root/'image.raw'
        subprocess.run([self.exe,src,image],check=True)
        with image.open('rb') as f:
            m=f.read(512);self.assertEqual(m[-2:],b'\x55\xaa');self.assertEqual(m[450],14)
            start,size=struct.unpack_from('<II',m,454);self.assertEqual(start,2048)
            self.assertEqual(image.stat().st_size,(start+size)*512)
            f.seek(start*512);data=f.read()
        self.assertEqual(data[54:62],b'FAT16   ');self.assertEqual(data[43:54],b'AGENTFONE  ')
        n=int.from_bytes(data[22:24],'little')*512;root=512+2*n
        self.assertEqual(data[512:512+n],data[512+n:root]);self.assertEqual(data[root+32:root+43],b'INSTALL APK')
        self.assertEqual(data[root+64],0);self.assertEqual(struct.unpack_from('<I',data,root+60)[0],src.stat().st_size)
        offset=root+32*512;self.assertEqual(data[offset:offset+src.stat().st_size],src.read_bytes())
        part=self.root/'fat';part.write_bytes(data)
        fsck(part)
    def test_no_overwrite_or_invalid_input(self):
        out=self.root/'out';source=self.root/'junk.apk';source.write_bytes(b'not a package');src=self.src
        link=self.root/'link.apk';link.symlink_to(src.resolve());large=self.root/'large.apk'
        with large.open('wb') as f:f.write(b'PK\x03\x04');f.truncate(513*1024**2)
        for bad in (source,link,large):
            self.assertNotEqual(subprocess.run([self.exe,bad,out]).returncode,0);self.assertFalse(out.exists())
        out.write_bytes(b'preserve');self.assertNotEqual(subprocess.run([self.exe,src,out]).returncode,0);self.assertEqual(out.read_bytes(),b'preserve')
    def test_gps_pair(self):
        src=self.src
        monitor=self.monitor
        image=self.root/'pair.raw'
        subprocess.run([self.exe,src,image,monitor],check=True)
        with image.open('rb') as fd:
            fd.seek(2048*512);data=fd.read()
        size=512*data[13];fat_sz=512*int.from_bytes(data[22:24],'little')
        root=512+2*fat_sz;start=root+32*512
        self.assertEqual(data[512:512+fat_sz],data[512+fat_sz:root]);self.assertEqual(data[root+96],0)
        seen=set()
        for i,(name,apk) in enumerate([(b'GPSTEST APK',src),(b'MONITOR APK',monitor)],start=1):
            entry=root+32*i
            self.assertEqual(data[entry:entry+11],name)
            self.assertEqual(data[entry+11],0x21)
            cluster,length=struct.unpack_from('<HI',data,entry+26);content=bytearray()
            while cluster!=0xffff:
                self.assertTrue(2<=cluster<32770 and cluster not in seen)
                seen.add(cluster);p=start+(cluster-2)*size
                content.extend(data[p:p+size]);cluster=struct.unpack_from('<H',data,512+cluster*2)[0]
            self.assertEqual(content[:length],apk.read_bytes());self.assertFalse(any(content[length:]))
        part=self.root/'fat-pair';part.write_bytes(data)
        fsck(part)
        invalid=self.root/'missing';bad=self.root/'bad.apk';bad.symlink_to(monitor.resolve())
        self.assertNotEqual(subprocess.run([self.exe,src,invalid,bad]).returncode,0)
        self.assertFalse(invalid.exists())
