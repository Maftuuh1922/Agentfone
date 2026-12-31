"""Read-only, pinned run and media. Run with python3 -B."""
from pathlib import Path
import sys, mmap, re, hashlib
HERE = Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent))
import candidate as c
import probe
from probe import require


def local():
    ram = (HERE.parent/'run-apex-w8dqcxup/enforcing.img').read_bytes()
    require(c.digest(ram)=='48f49572f3bfe235861d37532247c0922d0d422e4136d2550e01cd0fdb2eb4fb','trial ramdisk')
    block,_ = c.split(ram)
    name=b'system/bin/generic_init\0'
    i=block.index(name)
    h=block[i-110:i]
    require(h.startswith(b'070701') and int(h[94:102],16)==len(name),'newc')
    start=(i+len(name)+3)&~3
    return block[start:start+int(h[54:62],16)]


def policy():
    with (c.check.CACHE/'live.iso').open('rb') as f, mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ) as iso:
        require(hashlib.sha256(iso).hexdigest()==probe.ISO,'ISO')
        fs=probe.FS(iso,'system')
        for name in ('plat_file_contexts','plat_sepolicy.cil'):
            text=fs.lookup('system/etc/selinux/'+name).data().decode()
            for line in text.splitlines():
                if line.startswith(('/dev/block/loop','/dev/block/zram','(allow init loop_device ','(allow init tmpfs (blk_file','(allow ueventd loop_device ','(allow apexd loop_device ','(allow init block_device (blk_file','(allow init zram_device ','(allow ueventd dev_type (blk_file','(allow ueventd tmpfs (blk_file')):
                    yield line


if __name__=='__main__':
    elf=local()
    print(len(elf),c.digest(elf))
    print([x for x in elf.split(b'\0') if 0<len(x)<125 and (b'mode=0755' in x or b'devtmpfs' in x or b'/dev",' in x or b'loop-control' in x)])
    print(*policy(),sep='\n')
