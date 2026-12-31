"""Read-only vendor EROFS experiment; preserve the two init overlays."""
import os, struct, subprocess as sp
from build import c, source, HERE, RD, BASE, require


def readonly(block):
    row=c.check.fstab().splitlines(True)[4].encode()
    require(row.split()[:3]==[b'overlay',b'/vendor',b'overlay'] and block.count(row)==1,'vendor row')
    return block.replace(row,b'#'+b' '*(len(row)-2)+b'\n')


def build():
    os.umask(0o077)
    baseline=BASE.with_name('enforcing.img').read_bytes()
    c.validate(c.original(),baseline)
    block,tail=c.split(baseline)
    edited=readonly(block)
    compressed=c.codec(edited,True)
    image=c.MAGIC+struct.pack('<I',len(compressed))+compressed+tail
    require(c.split(image)==(edited,tail),'round trip')
    src=source().replace(RD,'ro.img').replace(c.digest(baseline),c.digest(image))
    require(src.count(c.digest(image))==1 and 'androidboot.selinux=enforcing' in src,'integrity')
    out=HERE/'ro-out'
    out.mkdir(mode=0o700)
    (out/'ro.img').write_bytes(image)
    (out/'ro.img').chmod(0o400)
    (out/'runner.m').write_text(src)
    sp.run(['clang','-arch','x86_64','-fobjc-arc','-Wall','-Wextra','-Werror','-framework','Cocoa','-framework','Virtualization','runner.m','-o','trial'],cwd=out,check=True)
    sp.run(['codesign','-s','-','--entitlements',HERE.parent.parent/'vz.plist','trial'],cwd=out,check=True)
    sp.run([out/'trial','--check'],check=True)

if __name__=='__main__':build()
