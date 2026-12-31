"""Build/verify an isolated diagnostic. This program never launches the VM."""
import argparse
import ctypes as c
import hashlib
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import check
import probe
from probe import require

HERE = Path(__file__).resolve().parent
OUT = HERE/'out'
MAGIC = bytes.fromhex('02214c18')
KERNEL = '4a34545b753ed120acbcbedf3004aa8939512856cc3c1f1f0cf52de01f1aea1b'
def compression_lib():
    return c.CDLL('/usr/lib/libcompression.dylib')


def digest(data):
    return hashlib.sha256(data).hexdigest()


def original():
    image = (check.CACHE/'ramdisk-all-combined.img').read_bytes()
    require(digest(image)==check.RAM_HASH,'ramdisk mismatch')
    return image


def codec(data,encode=False):
    lib = compression_lib()
    fn = lib.compression_encode_buffer if encode else lib.compression_decode_buffer
    fn.argtypes = [c.c_void_p,c.c_size_t,c.c_char_p,c.c_size_t,c.c_void_p,c.c_int]
    fn.restype = c.c_size_t
    buf = c.create_string_buffer(8388608)
    n = fn(buf,len(buf),data,len(data),None,0x101)
    require(0<n<len(buf),'LZ4')
    return buf.raw[:n]


def split(image):
    require(image.startswith(MAGIC),'legacy LZ4')
    end = 8+struct.unpack_from('<I',image,4)[0]
    require(image[end:end+4]==MAGIC,'first stream boundary')
    return codec(image[8:end]), image[end:]


def edit(block):
    text = check.fstab()
    check.candidate(text)  # require exact reviewed source
    row = text.splitlines(True)[1].encode()
    require(block.count(text.encode())==1 and block.count(row)==1,'unique fstab')
    # Comment out one row, keeping every newc length, offset and padding intact.
    return block.replace(row,b'#'+b' '*(len(row)-2)+b'\n')


def make(image):
    require(digest(image)==check.RAM_HASH,'input')
    block,tail = split(image)
    data = codec(edit(block),True)
    return MAGIC+struct.pack('<I',len(data))+data+tail


def validate(image,trial):
    require(digest(image)==check.RAM_HASH,'input')
    block,tail = split(image)
    # Reject foreign compressed bytes before native decoding.
    require(trial==make(image),'noncanonical candidate')
    new,rest = split(trial)
    require(new==edit(block) and tail==rest,'unexpected archive changes')
    pos = block.index(check.fstab().encode())
    rows = new[pos:pos+len(check.fstab())].decode().splitlines(True)
    require(rows[1].startswith('#') and ''.join(rows[:1]+rows[2:])==check.candidate(check.fstab()),'fstab delta')


def runner(image):
    src = (HERE.parent/'main.m').read_bytes()
    require(digest(src)=='2a70937db8490d595af5a896b9d11d241bf90dc467509ac54c55327056d819f6','review changed host source')
    lines = src.decode().splitlines(True)
    def section(a,b):
        return ''.join(lines[a-1:b])
    s = section(1,4)+section(6,23)+'''
    if(argc!=2 || (strcmp(argv[1],"--check") && strcmp(argv[1],"--live-enforcing")))return 64;
    BOOL check=!strcmp(argv[1],"--check");
    alarm(check?90:160);
    NSURL *rd=[NSBundle.mainBundle.executableURL.URLByDeletingLastPathComponent URLByAppendingPathComponent:@"enforcing.img"];
'''
    s += section(29,33).replace('asset(@"ramdisk-all-combined.img")','rd').replace(check.RAM_HASH,digest(image)).replace('swiftshader','swiftshader androidboot.selinux=enforcing')
    s += section(44,65).replace('(isolated?2304ULL:3072ULL)','3072ULL').replace('commands.fileHandleForReading','nil').replace('(isolated?GWWidth:1024)','1024').replace('(isolated?GWHeight:768)','768').replace('isolated?@[]:','').replace('lab?NSApplicationActivationPolicyRegular:','').replace('Uji offline','Enforcing diagnostic')
    s += section(89,94).replace('if(!lab)dispatch_after','dispatch_after').replace('360LL','60LL')
    require(s.count('androidboot.selinux=enforcing')==1 and 'permissive' not in s and 'isolated' not in s,'unsafe configuration')
    return s


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--build',action='store_true')
    args = parser.parse_args()
    os.umask(0o077)
    probe.inspect()
    require(digest((check.CACHE/'kernel').read_bytes())==KERNEL,'kernel')
    old = original()
    if args.build:
        require(not OUT.exists() and not OUT.is_symlink(),'out already exists; verify without --build')
        trial = make(old)
        validate(old,trial)
        OUT.mkdir(mode=0o700)
        with (OUT/'enforcing.img').open('xb') as f:
            f.write(trial)
        (OUT/'enforcing.img').chmod(0o400)
        with (OUT/'runner.m').open('x') as f:
            f.write(runner(trial))
        with tempfile.TemporaryDirectory(dir=OUT) as temp:
            subprocess.run(['clang','-arch','x86_64','-Wall','-Wextra','-Werror','-fobjc-arc','-framework','Cocoa','-framework','Virtualization','runner.m','-o','trial'],cwd=OUT,env=dict(os.environ,TMPDIR=temp,CLANG_MODULE_CACHE_PATH=temp),check=True)
        subprocess.run(['codesign','-s','-','--entitlements',HERE.parent/'vz.plist',OUT/'trial'],check=True)
    require(not OUT.is_symlink() and all(not (OUT/p).is_symlink() for p in ('enforcing.img','runner.m','trial')),'symlink')
    image = (OUT/'enforcing.img').read_bytes()
    validate(old,image)
    require((OUT/'runner.m').read_text()==runner(image),'runner source mismatch')
    subprocess.run(['codesign','--verify','--strict',OUT/'trial'],check=True)
    print('validated ramdisk',digest(image))


if __name__=='__main__':
    main()
